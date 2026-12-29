# 🧰 Study 11 — বাকি সব RE Tools Coverage

> **Clean-room নিয়ম:** IDM-এর কোনো exe/dll/sys চালানো হয়নি, code copy হয়নি, license bypass দেখা হয়নি।
> এই slice-এর কাজ প্রতিটা বাকি tool যাচাই করে সৎ status লেখা — কোনো tool বাদ নয়, কিন্তু
> অপ্রযোজ্য/paid/Windows-runtime tool জোর করে চালানোর ভানও নয়।

## 🔎 এই Linux VM-এ যাচাই (2026-12-29)

- ✅ পাওয়া গেছে: `radare2/r2` (slice 2-এর tool), Python 3.12 + `pefile`, Java
- ❌ পাওয়া যায়নি: নিচের table-এর **সব** tool (binary ও Python module দুটোই check করা:
  `capstone`, `unicorn`, `angr`, `z3`, `yara`, `frida` module-ও নেই)
- 🪟 এই VM Linux x86_64 — Windows binary এখানে native চলবে না, আর clean-room নিয়মে
  IDM চালানো এমনিতেও নিষেধ

## 📊 Full Coverage Table

| Tool | IDM (Windows native C/C++)-এ প্রযোজ্য? | Free/Paid | কোথায় চলে | কী logic শেখাত | সৎ status |
|---|---|---|---|---|---|
| 🟦 **x64dbg** | 🟡 মাঝারি — debugger দিয়ে runtime আচরণ (segmentation সিদ্ধান্ত, resume state) দেখা যেত | ✅ Free (open source) | 🪟 শুধু Windows, চলমান process লাগে | কোন শর্তে connection বাড়ে/কমে, error path, dialog flow-র আসল ক্রম | ❌ **ব্যবহার হয়নি** — Windows-only + IDM চালাতে হত, যা clean-room নিয়মে নিষেধ; VM-এও নেই |
| 🟪 **Frida** | 🟡 মাঝারি — API hook করে WinINet/WinHTTP call pattern দেখা যেত | ✅ Free | 🐧 host Linux-এ চললেও target Windows process লাগে | কোন API দিয়ে request যায়, header/cookie handling, capture trigger | ❌ **ব্যবহার হয়নি** — চলমান IDM process ছাড়া অর্থহীন; VM-এ install-ও নেই |
| 🔌 **API Monitor** | 🟡 মাঝারি — Windows API call-এর তালিকা/ক্রম | ✅ Free | 🪟 শুধু Windows, চলমান process লাগে | File/registry/network API ব্যবহারের ধরন, module-গুলোর দায়িত্ব ভাগ | ❌ **ব্যবহার হয়নি** — Windows-only dynamic tool; import table (slice 2/4) থেকে একই ধরনের স্থির ধারণা নেওয়া হয়েছে |
| 🔍 **Detect It Easy (DIE)** | 🟢 বেশি — compiler/packer/entropy চেনা | ✅ Free | 🐧 Linux build আছে, 🪟 Windows-ও | IDM packed কিনা, কোন compiler, section entropy — static analysis কতটা বিশ্বাসযোগ্য | ❌ **ব্যবহার হয়নি** — VM-এ নেই; সমতুল্য ধারণা PE structure slice (3) থেকে: section/import দেখে native, অ-packed ধাঁচ বোঝা গেছে 🔍 |
| 🔢 **HxD** | 🟡 কম–মাঝারি — hex editor, `.dat/.dt` state file-এর গঠন আন্দাজ | ✅ Free | 🪟 শুধু Windows (Linux-এ `xxd`/hexdump সমতুল্য) | Binary state file-এ field সাজানো, magic bytes আছে কিনা | ❌ **ব্যবহার হয়নি** — proprietary state content পড়ে copy করার ঝুঁকি এড়াতে slice 6-এ শুধু নাম/আকার inventory নেওয়া হয়েছে; JDM-এ SQLite, তাই দরকারও কম |
| 📝 **Regshot** | 🟢 বেশি — install/চালানোর আগে-পরে registry diff | ✅ Free | 🪟 শুধু Windows | Settings কোথায় থাকে, autostart/native-messaging/shell registration কোন key-তে | ❌ **ব্যবহার হয়নি** — Windows runtime লাগে; slice 6-এ inference হিসেবে লেখা: settings সম্ভবত Registry-তে, যাচাই user-এর Windows observation-এ |
| 🚀 **Autoruns** | 🟡 মাঝারি — startup entry, shell extension, service তালিকা | ✅ Free (Sysinternals) | 🪟 শুধু Windows | Autostart পদ্ধতি, Explorer shell extension registration, driver service entry | ❌ **ব্যবহার হয়নি** — Windows-only; folder tree + file নাম থেকে registration-এর ধরন inference করা হয়েছে 🔍 |
| 🟪 **ILSpy / dnSpy** | 🔴 **না** — .NET decompiler; IDM native C/C++, .NET নয় | ✅ Free | ILSpy 🐧 cross-platform, dnSpy 🪟 Windows | কিছুই না — ভুল platform-এর tool | ❌ **ব্যবহার হয়নি, প্রযোজ্যও নয়** — native binary-তে .NET decompiler চলবে না |
| 🤖 **JADX / apktool** | 🔴 **না** — Android APK decompile/resource | ✅ Free | 🐧 Linux-এ চলে (Java) | কিছুই না — IDM-এর Android অংশ এই project-এ নেই | ❌ **ব্যবহার হয়নি, প্রযোজ্যও নয়** — Windows desktop app-এর সঙ্গে সম্পর্ক নেই |
| 🧠 **Volatility** | 🔴 প্রায় না — RAM image থেকে process/memory forensics | ✅ Free | 🐧 Linux-এ চলে, কিন্তু Windows memory image লাগে | তত্ত্বে চলমান অবস্থার segment/state, বাস্তবে অতিরিক্ত ও অনধিকারমূলক | ❌ **ব্যবহার হয়নি** — memory image নেই, নেওয়ার প্রশ্নও ওঠে না; download manager design শেখার সঠিক পথ নয় |
| 📡 **Binwalk** | 🔴 **না** — firmware/embedded image থেকে file বের করা | ✅ Free | 🐧 Linux-এ চলে | কিছুই না — IDM firmware নয়, সাধারণ PE installer/folder | ❌ **ব্যবহার হয়নি, প্রযোজ্যও নয়** — zip inventory-ই যথেষ্ট ছিল |
| 🎯 **YARA** | 🟡 কম — binary-তে pattern/string খোঁজা | ✅ Free | 🐧 Linux-এ install করা যায় | কোন library/protocol-এর চিহ্ন আছে কিনা (যেমন TLS, HTTP header নাম) | ❌ **ব্যবহার হয়নি** — VM-এ নেই; proprietary string pattern খোঁজা clean-room সীমার কাছাকাছি, import metadata থেকেই প্রয়োজনীয় ধারণা পাওয়া গেছে |
| 🔄 **RetDec / Snowman** | 🟡 মাঝারি — native decompiler, Ghidra-র বিকল্প | ✅ Free | 🐧 Linux build আছে | Function-এর logic ধাঁচ, Ghidra ফল cross-check | ❌ **ব্যবহার হয়নি** — VM-এ নেই; decompiled code deliverable-এ রাখা নিষেধ, আর Ghidra/radare2 slice-ই এই স্তর cover করে |
| 🧮 **angr / Z3** | 🟡 কম — symbolic execution/solver, শর্তের পথ খোঁজা | ✅ Free | 🐧 Linux-এ pip install করা যায় | জটিল শর্ত (যেমন split threshold) গাণিতিকভাবে বোঝা — তত্ত্বে | ❌ **ব্যবহার হয়নি** — VM-এ নেই; download engine-এর logic আচরণ/spec থেকে বোঝা সহজ, symbolic execution এখানে অতিরিক্ত ভারী |
| ⚙️ **Capstone / Unicorn** | 🟡 কম–মাঝারি — disassembly library / CPU emulator | ✅ Free | 🐧 Linux-এ pip install করা যায় | নির্দিষ্ট ছোট function আলাদা করে চালিয়ে আচরণ বোঝা | ❌ **ব্যবহার হয়নি** — VM-এ module নেই; radare2-র disassembly-ই যথেষ্ট, আলাদা emulator দরকার পড়েনি |
| 🟥 **IDA Pro** | 🟢 বেশি — সেরা static analysis/decompiler | ❌ **Paid** (বাণিজ্যিক license) | 🐧 Linux ও 🪟 Windows দুটোতেই | Ghidra-র চেয়ে পরিষ্কার function/call-graph ধারণা | ❌ **ব্যবহার হয়নি** — paid license নেই, VM-এও নেই; free Ghidra/radare2 দিয়ে একই স্তরের শিক্ষা নেওয়া হচ্ছে |
| 🟥 **Binary Ninja** | 🟢 বেশি — আধুনিক static analysis | ❌ **Paid** | 🐧 Linux ও 🪟 Windows | Function logic ও data-flow ধাঁচ | ❌ **ব্যবহার হয়নি** — paid license নেই; উপরের একই কারণ |

## 🧭 সারসংক্ষেপ — কেন সব tool চালানো হয়নি, তবু কিছু বাদ পড়েনি

| কারণ | Tool |
|---|---|
| 🔴 ভুল platform (IDM native Windows C/C++) | ILSpy/dnSpy (.NET), JADX/apktool (Android), Binwalk (firmware), Volatility (RAM forensics) |
| 🪟 Windows runtime + চলমান IDM লাগে (clean-room নিষেধ) | x64dbg, Frida, API Monitor, Regshot, Autoruns, HxD |
| ❌ Paid license নেই | IDA Pro, Binary Ninja |
| 🐧 Linux-এ চললেও VM-এ নেই / বাড়তি মূল্য কম | Detect It Easy, YARA, RetDec/Snowman, angr/Z3, Capstone/Unicorn |

- ✅ **শিক্ষার স্তর হিসেবে** সব cover: static (Ghidra/radare2/PE/dependency), network,
  state file, browser, driver, UI, engine — slice 1–10
- 🦀 JDM design-এ যা সত্যিই কাজে লাগবে: extension + native messaging, WinDivert,
  dynamic segmentation, SQLite + sparse file — কোনোটার জন্যই উপরের বাকি tool বাধ্যতামূলক নয়
- 🪟 User চাইলে নিজের Windows-এ নিরাপদ observation: **Process Monitor + Wireshark**
  (আচরণ দেখা), Regshot/Autoruns (registration দেখা) — debugger/hook ছাড়াই

> **সৎ কথা:** "সব tool ব্যবহার" মানে প্রতিটা tool জোর করে চালানো নয় — প্রযোজ্য tool
> ব্যবহার, অপ্রযোজ্য কেন অপ্রযোজ্য তা প্রমাণসহ লেখা। এই file-এ ১৭টা entry-র প্রতিটার
> status সেইভাবেই দেওয়া হলো। কোনোটাই ব্যবহার হয়েছে বলে দাবি করা হয়নি, কারণ হয়নি।
