# JDM UI CI Test Plan — Side-by-Side Screenshot Compare

নিয়ম: GitHub CI-তে **শুধু JDM build/run হবে**। IDM-এর কোনো binary (exe/dll/sys) CI-তে কখনো run করা হবে না — reference হিসেবে থাকবে শুধু owner-এর দেওয়া screenshot।

## ১. CI পরিবেশ

| Tool | কাজ | Free |
|---|---|---|
| GitHub Actions `windows-latest` runner | আসল Windows-এ JDM build + run | ✅ |
| Rust stable + `x86_64-pc-windows-msvc` | JDM.exe build | ✅ |
| Inno Setup | installer package যাচাই | ✅ |
| PowerShell screenshot script | window-এর ছবি তোলা | ✅ |
| ImageMagick / pixel-diff script | reference-এর সাথে pixel তুলনা | ✅ |

| সেটিং | মান |
|---|---|
| Resolution | 1920×1080 fixed |
| DPI scaling | 100% (96 DPI) fixed, পরে 125%/150% আলাদা run |
| Theme | Light ও Dark — দুটোই আলাদা run |
| Font | Windows default (Segoe UI), owner-এর PC-র মতো |

## ২. কোন কোন window/dialog-এর screenshot

| Window/Dialog | Reference screenshot |
|---|---|
| Main window (toolbar, category tree, table) | Owner দেবে |
| Add Download dialog | Owner দেবে |
| Download progress dialog | Owner দেবে |
| Options/Settings প্রতিটি tab | Owner দেবে |
| Scheduler dialog | Owner দেবে |
| Site Grabber dialog | Owner দেবে |
| Registration dialog (নাম/email/serial) | Owner দেবে |
| About dialog | Owner দেবে |
| Tray menu / right-click menu | Owner দেবে |
| Installer প্রতিটি ধাপ | Owner দেবে |

## ৩. কাজের ধাপ

| ধাপ | কাজ |
|---|---|
| ১ | CI-তে JDM build (clippy zero warning, test pass) |
| ২ | Fixed DPI/resolution-এ JDM UI launch |
| ৩ | প্রতিটি window/dialog খুলে screenshot তোলা |
| ৪ | Owner-এর reference screenshot-এর পাশাপাশি (side-by-side) রাখা |
| ৫ | Pixel diff report: কত % pixel মিলল, কোথায় অমিল (diff ছবিসহ) |
| ৬ | অমিল অনুযায়ী size/spacing/color/font ঠিক করা |
| ৭ | আবার CI run — কাছাকাছি না হওয়া পর্যন্ত iterate |

## ৪. সৎ সীমা

| বিষয় | সত্যি কথা |
|---|---|
| Pixel হুবহু ১০০% | Guarantee নেই — font rendering, DPI, নিজের icon-এর কারণে সামান্য অমিল থাকবেই |
| লক্ষ্য | Layout/size/spacing/color প্রায় হুবহু, diff report দিয়ে প্রমাণসহ |
| IDM binary | CI-তে কখনো run নয়; শুধু owner-এর screenshot reference |
| শেষ যাচাই | Owner-এর নিজের Windows PC-তে test-ই চূড়ান্ত |

## ৫. Visual regression tools ও terms

| Tool | কাজ | Free |
|---|---|---|
| Visual Regression Testing | ছবি মিলিয়ে পরীক্ষা (পুরো পদ্ধতিটার নাম) | ✅ |
| Pixel Diff | প্রতি pixel-এর পার্থক্য মাপা, diff ছবি বানানো | ✅ |
| SSIM | ছবির মিল শতকরা (%) মাপা | ✅ |
| ImageMagick `compare` | দুই ছবি মেলানো, diff ছবি + সংখ্যা দেওয়া | ✅ |
| odiff | দ্রুত pixel diff (Rust binary) | ✅ |
| pixelmatch | ছোট JS pixel diff library | ✅ |
| Playwright Screenshot | browser/extension popup-এর ছবি তোলা | ✅ |
| Percy | cloud-এ ছবি তুলনা service | ❌ paid — ব্যবহার হবে না |

CI-তে শুধু free tool ব্যবহার হবে: ImageMagick `compare` / odiff দিয়ে pixel diff, SSIM দিয়ে মিলের %, Playwright দিয়ে extension popup-এর screenshot। Percy paid বলে বাদ।
