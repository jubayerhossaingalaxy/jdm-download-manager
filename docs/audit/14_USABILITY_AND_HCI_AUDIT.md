# 14 — Usability and HCI Audit (expert review, not user testing)

| Heuristic | Result | Evidence |
|---|---|---|
| 1 Visibility of system status | FAILED | 24 status messages discarded (BUG-FN-14); failures shown with an information icon (FN-15); startup failure invisible (FN-04) |
| 2 Match with the real world | PASS | download-manager vocabulary (queue, category, resume) |
| 3 User control and freedom | FAILED | Redownload deletes without confirmation (FN-07); no cancel for grabber explore (FN-26) |
| 4 Consistency and standards | PARTIAL | two fonts/button metrics (UI-17); Esc/Enter inconsistent (UI-08) |
| 5 Error prevention | PARTIAL | silent numeric fallbacks (UI-11); duplicate link ask ✅ |
| 6 Recognition rather than recall | PASS | toolbar labels + categories tree |
| 7 Flexibility and efficiency | FAILED | shortcuts don't work when the list has focus (FN-09); Find Next = reopen (UI-04) |
| 8 Aesthetic and minimalist design | PASS (main window) / PARTIAL (Downloads menu 24 items) | — |
| 9 Help users recognise/recover from errors | FAILED | no retry/details in error boxes (FN-15) |
| 10 Help and documentation | PARTIAL | 4 own pages, wrong menu names (UI-03) |

Cognitive load: the main task (add → watch → open) is 2 clicks; configuration is well grouped. Fitts: 17px rows are small targets but match the reference. Real user testing: NOT RUN.
