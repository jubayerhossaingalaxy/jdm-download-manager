# 03 — Requirement Traceability Matrix

Requirement → planned inventory # (`docs/jdm-window-inventory.md`) → screen (04) → finding (20/24) → fix (roadmap item in 30) → verification (planned test / evidence).

| Req | Planned # | Screen | Finding | Fix | Verification |
|---|---|---|---|---|---|
| FR-01 add download | 19 | DLG-001 | BUG-FN-19, FN-21, UI-02 | R6, R5 | Windows screenshot; GDI count test |
| FR-02 segmented download | — | — | SEC-02, SEC-03 | R9 | engine unit tests (If-Range, head cap) |
| FR-03 download status | 35–37 | DLG-005 | BUG-FN-10, FN-17 | R7 | Windows screenshot |
| FR-04 duplicate link | 29 | DLG-002 | BUG-FN-10 (remember box) | R7 | Windows check |
| FR-05 file exists | 28 | generic | — | — | existing tests |
| FR-06 queue / scheduler | 79–90 | DLG-007, DLG-011 | BUG-FN-08, FN-22, UI-11 | R8 | unit test for one schedule model |
| FR-07 categories | 6–9 | DLG-012, C-003 | custom categories not editable | R12 (optional) | Windows check |
| FR-08 grabber | 107–110 | DLG-013 | BUG-FN-26 | R8 | Windows check (Stop) |
| FR-09 batch / import / export | 21–24 | generic | BUG-FN-15 | R5 | Windows check |
| FR-10 extension capture | 91–98 | SCR-002, DLG-001 | **BUG-FN-01 (P0)**, UI-12 | **R0** | integration test with spool fixture + Windows run |
| FR-11 WinDivert capture | — | — | SEC-07, crate unwired | owner decision (D2) | — |
| FR-12 tray | — | C-006/007 | BUG-FN-25, FN-08 | R4 | Windows check |
| FR-13 registration | 99 | DLG-008 | BUG-FN-12, SEC-05 | R6 | unit test with `jdm-license` |
| FR-14 auto-update | 102–103 | DLG-010 | BUG-FN-13, SEC-04 | R7 (owner decision D1) | unit test with signed manifest |
| FR-15 themes | 73 | all | BUG-FN-19, UI-14 | R6 | Windows screenshots dark/light |
| FR-16 help | 106 | POP-004 | BUG-UI-03, FN-11 | R11 | link/menu check script |
| FR-17 installer | — | SCR-003/004 | BUG-FN-27, UI-23/24 | R10 | CI windows job (ISCC) |
| FR-18 languages | 74 | View ▸ Language | BUG-FN-11 | R9 (owner decision D3) | key-coverage test |
| FR-19 video panel | 91–94 | SCR-002, generic | UI-12 | R12 (optional) | Windows + browser |
| FR-20 single instance | — | startup | BUG-FN-05 | R2 | launch twice on Windows |
| NFR-01 build quality | — | — | — | baseline | `28_TEST_RESULTS.md` |
| NFR-02 no clipping | — | all | BUG-UI-21 | R3 | Windows screenshots at 100/125/150 % |
| NFR-03 controls work | — | all | BUG-FN-10, FN-16 | R7, R8 | per-screen checklist |
| NFR-04 keyboard / UIA | — | all | BUG-FN-09 | R5 | keyboard walkthrough |
| NFR-05 DPI | — | all | BUG-UI-01 | R3 | screenshots at 125/150 % |
| NFR-06 responsive | — | SCR-001 | BUG-FN-23 | R4 | resize test |
| NFR-07 light / native | — | — | — | — | exe size 4.2 MB ✅ |
| NFR-08 honest failure | — | startup, dialogs | BUG-FN-04, FN-14, FN-15 | R2, R5 | injected failure test |
| NFR-09 no secrets in logs | — | — | — | — | source grep ✅ |
| NFR-10 clean-room | — | — | — | — | source review ✅ |
| NFR-11 data preserved | — | installer | uninstaller HKCU/spool leftovers | R10 | installer run (CI) |
| NFR-12 performance | — | SCR-001 | BUG-PERF-01 | R1 | idle CPU measurement |
| NFR-13 Bangla text | — | all | BUG-FN-11, GDI shaping | D3 | Windows screenshot |
| NFR-14 reproducible | — | — | no toolchain pin | R10 | `rust-version` added |

Coverage: 20 functional + 14 non-functional + 4 UX requirements; every one maps to a screen or an explicit "no screen" (engine) row; 24 findings map to a roadmap item, 3 need an owner decision (D1–D3), 0 are unmapped.
