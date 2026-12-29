# JDM Visual Regression Harness

নিয়ম: শুধু **JDM** run/screenshot হবে। IDM-এর কোনো binary CI/local-এ run নয়;
reference থাকবে শুধু owner-এর দেওয়া screenshot (`reference-main.png`)।

| Tool | কাজ | Free |
|---|---|---|
| `capture.ps1` | Windows-এ JDM.exe চালিয়ে main window-এর PNG screenshot | ✅ |
| `compare.py` | Pixel diff % + SSIM + diff ছবি (Pillow থাকলে PNG, না থাকলে PPM fallback) | ✅ |
| `compare.py --self-test` | Generated ছবি দিয়ে নিজের হিসাব যাচাই | ✅ |

## ব্যবহার

```powershell
# Windows / CI: screenshot তোলা (main window খুঁজে, restore+foreground করে,
# PrintWindow দিয়ে; ব্যর্থ হলে CopyFromScreen fallback)
powershell -ExecutionPolicy Bypass -File tests\visual\capture.ps1 -Exe dist\JDM.exe -Out jdm-main.png

# তুলনা (reference না থাকলে সৎভাবে "not measured", baseline pass)
python tests/visual/compare.py jdm-main.png
python tests/visual/compare.py jdm-main.png --reference tests/visual/reference-main.png `
    --min-similarity 95 --diff-out jdm-main.diff.png --json

# যেকোনো OS-এ harness-এর নিজের যাচাই
python3 tests/visual/compare.py --self-test
```

| আচরণ | মানে |
|---|---|
| Similarity % | Tolerance-এর (default channel-sum 30) মধ্যে থাকা pixel-এর %; size অমিল হলে overlap/max-area দিয়ে শাস্তি পায় |
| SSIM | 8×8 block grayscale SSIM (নিজের code, numpy লাগে না) |
| Diff ছবি | বদলে যাওয়া pixel লাল, বাকি dimmed original |
| Reference নেই | Similarity মাপা হয়নি বলে স্পষ্ট জানায়; `--require-reference` দিলে fail |
| Pillow নেই + PNG | চুপচাপ pass নয় — exit 2 দিয়ে কারণ বলে (PPM/PGM হলে stdlib দিয়েই চলে) |
| Exit code | 0 pass · 1 threshold/missing fail · 2 পড়তে না পারা |
