# JDM CI — workflow-scope blocked (honest status)

| বিষয় | সত্যি কথা |
|---|---|
| Workflow ফাইল | `docs/ci/ci.yml` — ইচ্ছা করে এখানে রাখা |
| `.github/workflows/`-এ নেই কেন | বর্তমান GitHub token-এ `workflow` scope নেই; ওই পথে push করলে GitHub reject করবে |
| Push করা হয়েছে? | ❌ না — এই unit থেকে কোনো push/CI run হয়নি |
| চালু করতে হলে | Owner workflow scope দিলে, বা GitHub web UI দিয়ে ফাইলটা `.github/workflows/ci.yml`-তে বসালে, হুবহু একই ফাইল চলবে |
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
