# JDM testing — Linux first, mandatory before delivery

Owner rule (2026-12-30, "jora tali diye holeo" / "sob add kor"): every
delivery is tested on Linux first. No PASS claim without proof.

| Tool | কাজ | Free |
|---|---|---|
| `scripts/linux-test.sh` | fmt + clippy `-D warnings` + Rust tests + extension tests/validate + package + NSIS installer + Wine smoke | ✅ |
| Wine64 + Xvfb | আসল Windows `JDM.exe` headless run, process alive কিনা, startup/crash log | ✅ |
| xdotool | Window title খোঁজা/যাচাই | ✅ |
| ImageMagick `import`/`compare` | Screenshot + reference-এর সাথে RMSE diff | ✅ |
| SSIM + pixel diff | `tests/visual/compare.py` — exact/similarity/diff %, MAE/RMSE, 8x8-block SSIM, diff image; Wine/CI screenshot-এ reference থাকলে মাপে, না থাকলে self-test + honest not measured | ✅ |
| Playwright | Unpacked extension Chromium-এ load করে fixture page screenshot (`scripts/playwright-extension.mjs`) | ✅ |
| `docs/ci/ci.yml` | CI draft: Windows runner + Linux job (Wine/Xvfb/xdotool/ImageMagick/Playwright); workflow scope না থাকায় draft-ই থাকে | ✅ |

Install (Debian/Ubuntu): `apt install wine64 xvfb xdotool imagemagick`
Playwright: `npm i -D playwright && npx playwright install chromium`

Honest limits: Wine ≠ real Windows (tray/DWM/driver/SmartScreen owner-এর
Windows test-এই প্রমাণ হবে). Screenshot/reference না থাকলে compare
"skipped" বলবে, ভুয়া % নয়.
