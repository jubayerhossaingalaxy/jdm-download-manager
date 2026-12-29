# jdm-msghost

Browser extension ↔ JDM app সেতু (native messaging host)।

| অংশ | কাজ |
|---|---|
| Wire format | 4-byte little-endian length + UTF-8 JSON (Chrome/Edge/Firefox standard) |
| Message | `ping`, `get_status`, `download`, `download_batch` (সর্বোচ্চ 500), `video_candidate` — schema `extension/shared/protocol.js`-এর সাথে মিলিয়ে, দুই পাশেই validation |
| নিরাপত্তা | শুধু http/https URL, size cap (inbound 4 MB, outbound 1 MB Chrome limit), caller origin যাচাই, `JDM_ALLOWED_ORIGINS` allowlist ঐচ্ছিক |
| Privacy | Cookie কখনো পাঠানো/নেওয়া হয় না; log-এ URL লেখা হয় না, stdout শুধু protocol |
| Spool | Download request spool folder-এ একটা করে JSON file (atomic tmp+rename), app বন্ধ থাকলেও capture হারায় না |

Spool folder: `JDM_SPOOL_DIR` env, Windows-এ default `%LOCALAPPDATA%\JDM\spool`।
Parent integration-এ app সরাসরি IPC `Handler` implement করলে spool fallback থাকবে।

Host manifest template: `extension/native-host/` (installer আসল path বসাবে,
registry-তে Chrome/Edge/Firefox key লিখবে — installer-এর কাজ, এই crate-এর নয়)।
