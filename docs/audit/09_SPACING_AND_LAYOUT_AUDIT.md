# 09 — Spacing and Layout Audit

Measured constants are evidence (`docs/jdm-ui-measurements-v0.6.6.md`, v0.6.7 section).

| Surface | Padding / margins | Gaps | Verdict |
|---|---|---|---|
| Main window | menu 22px, toolbar 70px, pane frame x=6..148, table x=153..W−7, body margins = surface colour | toolbar buttons 66/82px, labels 60px | VERIFIED vs reference (within 3px on icon extents) |
| Configuration | tab strip (1,0,414,46), page (15,46,381,422), content x=20, OK/Help y=477 | rows 26px, edits 24px, buttons 22px | CONSISTENT within the dialog |
| Download status | tabs (7,3,513,27), info (12,34,503,138), bar y=180, buttons y=205, caption y=231, segments y=249, list y=273 | measured from frames | CONSISTENT |
| Registration | box (28,56)–(344,184), rows 25px, buttons y=194 | 9–10px between buttons | CONSISTENT |
| Scheduler | list (14,44,248,284), rule x=272, right pane x=288, buttons y=372 | 60px day columns | CONSISTENT after fix |
| Older dialogs (Queue/Category/Grabber/generic/flow) | label column 86/110/190/330px, edits 16/24px, buttons 22/30px, 8/20px gaps | — | INCONSISTENT (BUG-UI-17) |
| Main window minimum | none; toolbar needs 758px | — | FAILED (BUG-FN-23) |

Cross-dialog rules to adopt: dialog margin 13–16px · label column 110px (right-aligned) · edit height 23px (Segoe UI 9) · button 22px high, 8px gap · row pitch 25–26px · group boxes 1px `#ADADAD` (light) / `#636363` (dark).
