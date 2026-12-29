# 🧰 Study 12 — সব Free Linux Tools চালানো হলো

> Clean-room নিয়ম: কোনো IDM binary **চালানো হয়নি**, decompiled code / disassembly / proprietary string এই file-এ নেই, license অংশ ছোঁয়া হয়নি। শুধু metadata ও aggregate সংখ্যা, design-level শিক্ষা।
> Script: `study/study12_run.py` · Raw সংখ্যা: `study/study12-results.json`
> Target (৬টা): `IDMan.exe`, `IDMMsgHost.exe`, `IDMNetMon64.dll`, `IDMVMPrs64.dll`, `idmindex.dll`, `idmcchandler7_64.dll`

## 📋 সারসংক্ষেপ — Tool | কাজ | Free | অবস্থা

| Tool | কাজ | Free | অবস্থা |
|---|---|---|---|
| 🔍 Detect It Easy | Packer/compiler চেনা | ✅ | ⚠️ আসলটা install হয়নি, সমতুল্য PE analysis হয়েছে |
| 🎯 YARA | Pattern matching | ✅ | ✅ চলেছে (4.5.4) |
| 🔄 RetDec | Decompiler | ✅ | ❌ install হয়নি (নিচে কারণ) |
| 🔄 Snowman | Decompiler | ✅ | ❌ install হয়নি (নিচে কারণ) |
| 🧮 angr | Symbolic execution | ✅ | ✅ চলেছে (10.0.10, static parse) |
| 🧮 Z3 | Solver | ✅ | ✅ চলেছে (5.5.0) |
| ⚙️ Capstone | Disassembly library | ✅ | ✅ চলেছে (5.0.7, aggregate) |
| ⚙️ Unicorn | CPU emulator | ✅ | ✅ চলেছে (2.1.4, নিজের synthetic code) |
| 🔢 HxD-সমতুল্য hex | Hex inspection | ✅ | ✅ `od` + Python metadata |
| 🪝 Frida | Dynamic instrumentation | ✅ | ✅ install হয়েছে (17.32.3), attach করা হয়নি |
| 🪟 x64dbg / Process Monitor / Wireshark / Fiddler / TCPView / API Monitor / Regshot / Autoruns / Process Explorer | Windows dynamic | ✅ | ⏳ Windows-pending, এখানে চালানো যায়নি, ভান করা হয়নি |

---

## 🔍 Detect It Easy — ⚠️ সমতুল্য পদ্ধতি

- **Install:** apt-এ package নেই, তাই আসল DIE চলেনি। বদলে `pefile` 2024.8.26 দিয়ে একই প্রশ্নের উত্তর: packer আছে কিনা, compiler-এর ছাপ, entropy, overlay, Rich header, CLR।
- **Finding ✅:** ৬টার একটাতেও packer section নাম (UPX/ASPack/VMProtect ইত্যাদি) নেই; সর্বোচ্চ section entropy 6.15–6.60 (packed হলে সাধারণত ~7.5+) — **pack করা নয়**। সবগুলোতে Rich header আছে = MSVC toolchain-এর ছাপ। CLR directory শূন্য = .NET নয়, খাঁটি native।
- **Finding ✅:** ছোট module-গুলোর overlay byte হুবহু certificate directory-র আকারের সমান — ওটা লুকানো data নয়, **digital signature**। এই zip-এ শুধু `IDMan.exe` unsigned (আগের slice-এর সঙ্গে মিলে যায়)।
- **🦀 JDM শিক্ষা:** packer ছাড়া, signed, native — আমাদের Rust binary-ও একই পথে; UPX জাতীয় packer antivirus সন্দেহ বাড়ায়, ব্যবহার হবে না।

## 🎯 YARA 4.5.4 — ✅ চলেছে

- নিজের লেখা structural rule (`pe` module): PE কিনা, Winsock/WinINet/COM import, export সংখ্যা, GUI subsystem। কোনো proprietary string rule নয়।
- **Finding ✅:** `IDMan.exe` — শুধু `is_pe` + `gui_subsystem`; Winsock/WinINet **delay-import** বলে সাধারণ import rule-এ ধরা পড়ে না (আগের Ghidra finding-এর স্বাধীন যাচাই: network দেরিতে load হয়, startup হালকা)।
- **Finding ✅:** `IDMNetMon64.dll` Winsock+COM, `idmcchandler7_64.dll` WinINet+COM, `IDMVMPrs64.dll` ও `idmindex.dll` শুধু `many_exports` (645 ও 200) — খাঁটি library module, network/UI নেই।
- **🦀 JDM শিক্ষা:** YARA-ধাঁচের structural check আমাদের নিজের build-এও চলতে পারে — কোন module কী import করল, release-এর আগে যাচাই।

## 🔄 RetDec / Snowman — ❌ install হয়নি, সৎ কারণ

- apt-এ দুটোরই package নেই; pip-এ `retdec` নামে distribution নেই (যাচাই করা)। Source থেকে build এই VM-এর সময়/disk-এর বাইরে।
- ক্ষতি নেই: decompiler-এর কাজ **Ghidra 11.3.2** আগের slice-এ সত্যিই করেছে, আর decompiled code deliverable-এ রাখা আমাদের নিয়মেই নিষেধ। দ্বিতীয় decompiler নতুন design শিক্ষা দিত না।

## 🧮 angr 10.0.10 — ✅ চলেছে (static parse মাত্র)

- প্রথম চেষ্টায় `/tmp` ভরে (512 MB tmpfs) install ব্যর্থ হয়েছিল; জায়গা বদলে সফল। এই ব্যর্থতাটাও নথিভুক্ত।
- **যা করা হয়েছে:** ৩টা binary-র loader parse — architecture, entry point, section ও symbol সংখ্যা। **Symbolic execution / CFG emulation চালানো হয়নি**, কারণ তাতে IDM code execute করার শামিল হতো।
- **Finding ✅:** `IDMan.exe` x86, 5 section, 634 symbol; `IDMMsgHost.exe` x86, 88 symbol (পাতলা সেতু); `IDMVMPrs64.dll` AMD64, 6 section, 708 symbol (বড় export library) — আগের slice-গুলোর সঙ্গে মিলে যায়।
- **🦀 JDM শিক্ষা:** angr আমাদের নিজের engine-এর segment/state logic যাচাইয়ে কাজে লাগতে পারে, অন্যের binary চালিয়ে নয়।

## 🧮 Z3 5.5.0 — ✅ চলেছে

- নিজের segmentation design-এর constraint যাচাই: মোট 100 একক দুই connection-এ ভাগ, দুটোই ধনাত্মক, পার্থক্য সর্বোচ্চ 1 → **sat**, সমাধান 50/50।
- **🦀 JDM শিক্ষা:** split/queue/limiter-এর নিয়ম code লেখার আগেই solver দিয়ে যাচাই করা যায় — অসম্ভব constraint আগেই ধরা পড়ে।

## ⚙️ Capstone 5.0.7 — ✅ চলেছে (aggregate মাত্র)

- প্রতিটা binary-র entry point থেকে প্রথম 512 byte decode করে শুধু **সংখ্যা** রাখা হয়েছে: কয়টা instruction, কয় ধরনের mnemonic, call/jump/ret-এর অনুপাত। কোনো listing এই file-এ নেই।
- **Finding ✅:** 130–202 instruction / 512 byte, 20–28 ধরনের mnemonic — স্বাভাবিক compiler-generated code-এর ছাপ, obfuscation/virtualization-এর অস্বাভাবিক ঘনত্ব নয়। DIE-সমতুল্য "pack করা নয়" সিদ্ধান্তের দ্বিতীয় যাচাই।
- **🦀 JDM শিক্ষা:** নিজের release binary-তেও এমন aggregate check চালিয়ে অপ্রত্যাশিত code ঢুকল কিনা দেখা যায়।

## ⚙️ Unicorn 2.1.4 — ✅ চলেছে (নিজের synthetic code)

- **IDM code emulate করা হয়নি** — সেটা binary চালানোরই শামিল। বদলে নিজের লেখা ছোট x86-64 snippet (40 + 2) emulate করে ফল 42 পাওয়া গেছে; engine ঠিকমতো কাজ করে যাচাই হলো।
- **🦀 JDM শিক্ষা:** দরকার হলে নিজের parser/segment হিসাবের ছোট অংশ isolate করে test করা যাবে।

## 🔢 HxD-সমতুল্য hex inspection — ✅ metadata মাত্র

- HxD Windows-এর tool; এখানে `od` + Python দিয়ে header metadata: `MZ` signature ঠিক আছে, PE signature offset (IDMan.exe-তে 256), machine type, subsystem GUI (2), entry RVA, image base।
- কোনো hex dump / string এই file-এ তোলা হয়নি।
- **Finding ✅:** সব target-ই সুগঠিত PE, header-এ অস্বাভাবিক কিছু নেই।

## 🪝 Frida 17.32.3 — ✅ install, ⏳ attach নয়

- `frida-tools` install হয়েছে, version যাচাই হয়েছে, local device enumeration চলেছে।
- **Attach/inject করা হয়নি:** IDM এই Linux VM-এ চলছে না, আর চললেও dynamic instrumentation দিয়ে license-ঘেঁষা কিছু করা আমাদের নিয়মের বাইরে।
- **🦀 JDM শিক্ষা:** Frida-র আসল ব্যবহার হবে নিজের JDM build-এর runtime আচরণ test-এ, Windows-এ।

## 🪟 Windows-pending (ভান করা হয়নি)

x64dbg, Process Monitor, Process Explorer, Wireshark, Fiddler, TCPView, API Monitor, Regshot, Autoruns — সবই চলমান Windows + চলমান IDM চায়। এই Linux VM-এ কোনোটাই চলেনি। পথ তৈরি আছে: `docs/windows-observation-guide.md` — Jubayer-এর Windows observation থেকে screenshot/log এলে spec-এ যোগ হবে।

## ❌ Paid / প্রযোজ্য নয় (আগের slice-এর মতোই)

IDA Pro, Binary Ninja — paid, license নেই, Ghidra একই স্তর cover করেছে। ILSpy/dnSpy (.NET), JADX/apktool (Android), Binwalk (firmware), Volatility (RAM) — native Windows app-এ প্রযোজ্য নয়।

---

## 🏁 মূল সিদ্ধান্ত

সব free Linux-runnable tool হয় **সত্যিই চলেছে**, নয়তো **ব্যর্থতার কারণ লেখা আছে**। নতুন design তথ্য আগের slice-এর বাইরে বড় কিছু নয়, কিন্তু তিনটা স্বাধীন যাচাই মিলেছে: (১) packer নেই, MSVC native; (২) মূল app-এর network delay-loaded; (৩) parser/index module খাঁটি library। JDM-এর পথ — Rust native, SQLite, sparse file, extension capture, WinDivert — অপরিবর্তিত।
