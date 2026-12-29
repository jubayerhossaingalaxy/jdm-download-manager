# JDM CI — live (workflow scope granted 2026-12-30)

| বিষয় | সত্যি কথা |
|---|---|
| Workflow ফাইল | `.github/workflows/ci.yml` (canonical) + `docs/ci/ci.yml` sync copy |
| Account | jubayerhossaingalaxy, token scopes-এ `workflow` আছে |
| Push | main-এ push হলেই একবার CI run (milestone rule) |
| Windows job | fmt/clippy/test/coverage, Inno installer build, screenshot+SSIM, silent install/uninstall smoke |
| CI নিয়ম | বারবার CI নয় — আগে local check, fix নিশ্চিত, তারপর milestone-এ একবার |
| IDM binary | CI-তে কখনো run নয়; শুধু JDM build/run + owner-এর screenshot reference |

## CI যা যা যাচাই করে

| ধাপ | কাজ | Free |
|---|---|---|
| `cargo fmt --check` + clippy `-D warnings` | Format/lint zero warning | ✅ |
| `cargo test --workspace` (Windows) | আসল Windows-এ unit/integration test | ✅ |
| `scripts/coverage.ps1` / `.sh` | core/engine/store coverage-এর আসল % | ✅ |
| `node extension/package.mjs` | Chrome/Edge/Firefox extension dist | ✅ |
| `installer/build.ps1 -Version 0.3.0` | JDM.exe + Inno Setup দিয়ে `JDM-Setup.exe` + SHA-256 | ✅ |
| `tests/visual/capture.ps1` | আসল Windows-এ JDM main window-এর screenshot | ✅ |
| `tests/visual/compare.py` | Reference-এর সাথে similarity % / SSIM / diff ছবি | ✅ |

Reference screenshot (`tests/visual/reference-main.png`, owner দেবে) না থাকা
পর্যন্ত compare ধাপ সৎভাবে "similarity = not measured" বলবে — ভুয়া % নয়।
