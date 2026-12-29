# 🐧 Linux RE Tools Run — Study 13

> Clean-room: কোনো IDM binary চালানো হয়নি, decompiled code/disassembly/proprietary string dump নেই, license অংশ দেখা হয়নি। শুধু metadata/count/design-level। নমুনা: `IDMan.exe`, `IDMMsgHost.exe`, `IDMNetMon64.dll`, `IDMVMPrs64.dll`, `idmindex.dll` + সব 42 PE (checksec-equivalent)।

| Tool | কাজ | Free | অবস্থা |
|---|---|---|---|
| objdump | binutils PE metadata | ✅ | ✅ ব্যবহার হয়েছে — GNU Binutils 2.42 |
| readelf | ELF metadata | ✅ | ⚠️ চলেছে কিন্তু PE-তে প্রযোজ্য নয় ("Not an ELF file") |
| nm | Symbol table | ✅ | ✅ ব্যবহার হয়েছে — সব নমুনায় "no symbols" (stripped) |
| strings | String count (dump নয়) | ✅ | ✅ শুধু count নেওয়া হয়েছে |
| checksec | Security flags | ✅ | ⚠️ v2.6.0 install হয়েছে, কিন্তু ELF-only; PE-র জন্য pefile-equivalent ব্যবহার |
| pescan/pev | PE analysis | ✅ | ✅ pev 0.82 install, pescan+pesec+pehash চালানো হয়েছে |
| FLOSS | Obfuscated strings | ✅ | ✅ flare-floss 3.2.0, count-only |
| capa | Capability detection | ✅ | ✅ capa 10.0.0 + rules + signatures, MsgHost-এ চালানো |
| Vivisect | Static analysis | ✅ | ✅ install + MsgHost analysis (count-only) |
| Qiling | Binary emulation | ✅ | ⚠️ qiling 1.4.6 install যাচাই; emulation = binary চালানো, clean-room নিয়মে চালানো হয়নি |
| Triton | Symbolic execution | ✅ | ❌ pip install ব্যর্থ (network/package সমস্যা), ব্যবহার হয়নি |
| AFL++ | Fuzzing | ✅ | ⚠️ afl-fuzz++4.09c install যাচাই; fuzzing = binary চালানো, চালানো হয়নি |
| Valgrind | Debugging/profiling | ✅ | ⚠️ valgrind-3.22.0 install যাচাই; Windows PE-তে প্রযোজ্য নয়, চালানো হয়নি |
| DynamoRIO | Instrumentation | ✅ | ❌ apt-এ package নেই, install হয়নি; dynamic tool, এমনিতেও চালানো হতো না |
| strace | Call tracing | ✅ | ⚠️ আছে, কিন্তু dynamic + Windows binary, চালানো হয়নি |

## 🔍 Findings (design-level)

### objdump / nm / strings (count-only)
- `IDMan.exe` 6,726,656 bytes, pei-i386, 5 section; `.text` ~3.06 MB, `.rsrc` ~2.28 MB — UI resource-ভারী, আগের study-র সঙ্গে মিল।
- Import DLL count: IDMan 7, MsgHost 5, NetMon64 11, VMPrs64 মাত্র 2, idmindex মাত্র 2 — parser/index module খাঁটি leaf, JDM-এ আলাদা pure module সিদ্ধান্ত সমর্থিত।
- Export line count: VMPrs64 ~1290, idmindex ~400 (জোড়া গণনা), MsgHost 8 — বড় library surface বনাম পাতলা সেতু।
- Strings count (≥4): IDMan 45,826; MsgHost 578; NetMon64 8,506 — কোনো string content রাখা হয়নি।
- nm: সব নমুনায় symbol নেই — release stripped binary, JDM Rust release-ও strip করা হবে।

### checksec-equivalent (pefile, 42 PE)
- ASLR 36/42, NX/DEP 32/42, CFG মাত্র 1/42, signed (certificate directory) 40/42, ForceIntegrity 8/42।
- 🦀 JDM: সব binary-তে ASLR+NX+CFG, signing পরিকল্পনা শুরু থেকেই।

### pescan / pesec / pehash (IDMan.exe)
- File entropy 6.43 (normal) — packer-এর ছাপ নেই; section সব normal; TLS directory নেই; timestamp/entrypoint/DOS stub normal।
- pesec: ASLR yes, DEP/NX yes, SEH yes, stack cookies yes।
- 🦀 JDM installer/exe-তে একই স্বাভাবিক profile রাখা — antivirus সন্দেহ কমে।

### FLOSS (IDMMsgHost.exe, count-only)
- Output 665 line, তার মধ্যে static/stack string অংশ — content সংরক্ষণ করা হয়নি, মুছে দেওয়া হয়েছে।
- শিক্ষা: ছোট helper-এও string surface থাকে; JDM helper-এ অপ্রয়োজনীয় string/path রাখা যাবে না।

### capa (IDMMsgHost.exe)
- Capability namespace: file-system exists/read/write, registry query, mutex create/check, thread create/terminate, PDB path reference।
- মানে MsgHost শুধু সেতু নয় — file/registry/mutex ছোঁয়; 🦀 JDM MsgHost আরও পাতলা: শুধু framing + named pipe, file/registry সিদ্ধান্ত মূল app-এ।

### Vivisect (IDMMsgHost.exe, count-only)
- 96 function, 84 import, 5 export, 5 segment — Ghidra-র 83 function গণনার কাছাকাছি, ছোট helper নিশ্চিত।

## ⚠️ সৎ সীমা
- Triton/DynamoRIO install হয়নি — দাবি করা হয়নি।
- Qiling/AFL++/Valgrind/strace dynamic: binary চালানো clean-room নিয়মের বাইরে, শুধু install/version যাচাই।
- readelf/checksec ELF-only — PE-র জন্য pefile/pesec equivalent ব্যবহার হয়েছে।
