# 15 — Accessibility Audit (WCAG 2.2 AA + Windows UI Automation)

Automated scan: NOT RUN (no Windows). Manual source review below.

| Criterion | Status | Evidence |
|---|---|---|
| 1.1 text alternatives | N/A (text UI) | — |
| 1.4.3 contrast (text) | PARTIAL | dark text 9.5:1 ✅ · light muted 2.3:1 ❌ (BUG-UI-16) |
| 1.4.11 non-text contrast | PARTIAL | progress fill vs track ≈ 1.6:1 |
| 1.4.10 reflow / resize text | FAILED | fixed pixel layout, no DPI awareness (BUG-UI-01) |
| 2.1.1 keyboard | FAILED | Ctrl+N/F, F3, Del not delivered when the list/tree has focus; toolbar/menu not tab-reachable; access keys decorative (BUG-FN-09) |
| 2.4.3 focus order | PARTIAL | native controls order by creation; owner-drawn buttons skipped |
| 2.4.7 focus visible | PARTIAL | native yes; owner-drawn no (BUG-UI-22) |
| 2.4.11 focus not obscured | UNVERIFIED | needs runtime |
| 3.3.1 error identification | FAILED | errors are information-icon boxes without field focus (FN-15) |
| 3.3.3 error suggestion | FAILED | same |
| 4.1.2 name, role, value | FAILED | no UI Automation providers; owner-drawn buttons expose only their text; custom header/grid is a ListView (OK) |
| Timing (2.2.1) | PASS | shutdown countdown is cancellable |
| Target size (2.5.8) | PARTIAL | 17px rows (reference density) |

Platform: Windows UI Automation — `WM_GETOBJECT`/`UiaReturnRawElementProvider` not used; screen readers get the dialog title and native controls only.

Proposal (Stage B R5): keyboard delivery in table/tree subclasses (`WM_GETDLGCODE` + `WM_KEYDOWN` forwarding), `WS_TABSTOP` on owner-drawn buttons with a drawn focus rect, error boxes with `MB_ICONERROR`, Esc/Enter via `IsDialogMessageW` for all modeless dialogs, accessible names via `SetWindowText` on owner-drawn buttons (already) and a UIA `IRawElementProviderSimple` for the table header only if feasible.
