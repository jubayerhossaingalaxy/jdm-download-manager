# 23 — Performance and Benchmark Audit

**No benchmark was run** (no Windows runtime; startup/UI latency cannot be measured on Linux). Everything below is source-level.

| Metric | Status | Source observation |
|---|---|---|
| Cold / warm startup | NOT RUN | `run()` opens the store, registers the native host (registry writes), creates ~30 controls, starts a 500 ms timer |
| Idle CPU | POTENTIAL P2 | `WM_TIMER` every 500 ms runs `refresh_table` (delete + reinsert all rows, 8 messages per row), `arrange_items` (clone + sort), scheduler and clipboard checks — also while hidden in the tray (BUG-PERF-01) |
| UI input latency | UNVERIFIED | owner-drawn buttons repaint on `WM_DRAWITEM`; no hover tracking |
| Memory baseline / leaks | POTENTIAL | brush leak in File Info (BUG-FN-21); GDI objects created per paint (`CreateSolidBrush` + `DeleteObject` pairs are balanced elsewhere) |
| Rendering | UNVERIFIED | Direct2D for the progress bar; GDI elsewhere; `WM_ERASEBKGND` handled (no classical flicker on the main window) |
| Disk I/O | BUG-PERF-02 · P4 | resume state rewritten every 100 ms per active download (`engine lib.rs:1827`) — churn on synced folders |
| Network I/O | VERIFIED by tests | segmented downloads, HTTP/2 frame/HPACK caps (104 engine tests) |
| Large dataset | POTENTIAL | list rebuild cost grows linearly with the number of downloads twice per second |
| Long-running stability | UNVERIFIED | no soak test |

Measurement plan for Stage B (Windows): idle CPU over 60 s with 0 / 100 / 1,000 items; time to open Configuration; GDI object count before/after opening File Info 100×; startup time to first paint.
