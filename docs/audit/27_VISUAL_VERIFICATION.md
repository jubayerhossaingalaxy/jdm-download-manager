# 27 — Visual Verification

| Item | Status | Evidence |
|---|---|---|
| Main window vs owner references (dark, light) | PARTIAL — layout only | `scripts/preview_layout.py` simulation matched all 11 toolbar icon x-extents within 3px (`docs/jdm-ui-measurements-v0.6.6.md`); no JDM screenshot on Windows exists |
| Dialogs (Configuration, Download status, Scheduler) | PARTIAL — layout only | `scripts/preview_dialogs.py` → `download/jdm-v0.6.7-dialogs-simulation.png` (stand-in font DejaVu Sans, not Segoe UI) |
| Side-by-side pixel diff / SSIM | NOT RUN | `tests/visual/compare.py` exists but `reference-main.png` is absent and no CI run has happened |
| High-DPI (125/150 %) | NOT RUN | needs Windows |
| Before/After screenshots for fixes | NOT RUN | Stage B |
| Visual regression in CI | NOT RUN | `docs/ci/ci.yml` never executed (workflow not on GitHub) |

Checks that need a Windows screenshot first (cannot be decided from source): text clipping (BUG-UI-21), dark-theme dialog background (BUG-FN-19), Bangla shaping, ClearType appearance of 9pt text, themed scrollbars in dark mode.
