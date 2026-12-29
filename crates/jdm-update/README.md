# jdm-update

Auto-update-এর সিদ্ধান্তের অংশ — network/process এই crate চালায় না,
engine/app manifest ও installer byte আনে, এই crate যাচাই করে।

| অংশ | কাজ |
|---|---|
| Version | Semver তুলনা, prerelease (`0.2.0-beta.1 < 0.2.0`), downgrade কখনো offer নয় |
| Channel | Stable user beta দেখবে না, beta user দুটোই |
| Manifest | JSON validation: শুধু https URL, 64-hex SHA-256, size > 0, `minSupported`-এর নিচে থাকলে mandatory |
| Verify | Installer চালানোর আগে size + SHA-256 মিলিয়ে দেখা, না মিললে চালানো যাবে না |
| Installer args | Inno Setup silent upgrade args (data হিসেবে; চালানো app-এর কাজ) |

Update Available / Update Result window (window inventory #102/#103) এই
crate-এর `UpdateDecision` থেকে তথ্য পাবে। Installer filename সব version-এ
একই থাকে বলে UI-তে version সবসময় দেখাতে হবে।
