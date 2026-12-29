# 16 — Interaction and Motion Audit

| Item | Finding | Status |
|---|---|---|
| Hover / pressed feedback | native controls ✅; owner-drawn toolbar/menu buttons: pressed ✅, hover ✗, focus ✗ | PARTIAL (BUG-UI-22) |
| Click feedback | Resume/Stop/Delete act on the selection; enabled state reflects the whole list → silent no-ops (BUG-FN-16) | FAILED |
| Selection feedback | row selection cleared every 500 ms (BUG-FN-02) | FAILED |
| Drag and drop | drop target window accepts `.url`/text files (not raw links/`IDropTarget`); main window itself accepts nothing | PARTIAL |
| Context menus | table right-click ✅ (selects row, never greys items UI-09); tray ✅; tree right-click ✗ | PARTIAL |
| Keyboard | see 15 | FAILED |
| Confirmation / undo | confirmations: delete choice, clear completed, shutdown countdown ✅; Redownload ✗ (FN-07); no undo anywhere (reference parity) | PARTIAL |
| Loading feedback | File Info probes in a thread (size appears later); grabber has a status line but no stop (FN-26); no busy cursor | PARTIAL |
| Success feedback | complete dialog + balloon + sound ✅ (gated BUG-FN-06) | PARTIAL |
| Error feedback | message boxes (icon wrong) | PARTIAL |
| Motion / animation | none except the progress bar; menus animate natively; reduced-motion N/A | N/A |
| Dialog stacking | timer re-entrancy can stack dialogs (FN-29) | POTENTIAL |
