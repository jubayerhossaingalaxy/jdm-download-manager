# 17 — Responsive and Platform Audit

| Item | Status | Evidence |
|---|---|---|
| Window resizing | PARTIAL | panes/table resize with the window (clamped 100×50); toolbar needs 758px; no minimum size (BUG-FN-23) |
| Column hiding | PARTIAL | manual via Column chooser; no automatic hiding at small widths |
| DPI awareness | FAILED | not declared; 125–200 % scaling = bitmap stretch (BUG-UI-01) |
| Mixed DPI / multi-monitor | UNVERIFIED | follows from the above |
| Platform conventions | PARTIAL | native controls ✅; Esc/Enter inconsistent (UI-08); no tooltips |
| System theme | N/A by design | app has its own 5 themes (reference behaviour) |
| Font scaling | FAILED | fonts created from the system menu font only for the main window/new dialogs; older dialogs use a stock font |
| x64 / ARM64 | UNVERIFIED | x64 cross-built ✅; ARM64 not built this phase; hand-coded struct offsets assume 8-byte pointers (both targets OK) |
| Windows 10/11 | UNVERIFIED | no run; `DarkMode_Explorer` is an undocumented theme name (may change) |
| Linux/macOS | N/A | Windows-only product |
