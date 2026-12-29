# 🐧 Study 14 — বাকি Linux RE Tools

> Clean-room নিয়ম: কোনো IDM exe/dll/sys চালানো হয়নি, decompile/disassembly/proprietary string
> deliverable-এ নেই, license bypass দেখা হয়নি। Dynamic tool = শুধু install + version/import যাচাই।
> পরিবেশ: Ubuntu 24.04.5 LTS, x86_64, Python 3.12.3।

| Tool | কাজ | Free | অবস্থা |
|---|---|---|---|
| RetDec | Decompiler | ✅ | ✅ v5.0 download+extract, `--version` যাচাই; IDM decompile করা হয়নি |
| Snowman | Decompiler | ✅ | ❌ apt/pip-এ নেই; GitHub repo archived ও contents খালি, release নেই — build-এর source-ই পাওয়া যায়নি |
| Triton | Symbolic execution | ✅ | ✅ `triton-library` 1.0.0rc4 pip install, import + X86_64 context তৈরি যাচাই (PyPI-র `triton` অন্য ML package, নেওয়া হয়নি) |
| DynamoRIO | Instrumentation | ✅ | ✅ 9.0.1 download+extract, `bin64/drrun -version` যাচাই; কোনো binary-তে চালানো হয়নি |
| Qiling | Binary emulation | ✅ | ✅ 1.4.6 pip install, import যাচাই; IDM emulate করা হয়নি |
| AFL++ | Fuzzing | ✅ | ✅ 4.09c apt installed, `afl-fuzz -h` version যাচাই; fuzzing চালানো হয়নি |
| Valgrind | Debugging | ✅ | ✅ 3.22.0 apt install, `--version` যাচাই; কোনো binary-তে চালানো হয়নি |
| Manticore | Symbolic execution | ✅ | ❌ pip install ব্যর্থ — `pysha3` wheel build fail (Python 3.12-এ পুরনো dependency) |
| KLEE | Symbolic execution | ✅ | ❌ apt candidate নেই, PyPI-র `klee` অন্য package, release asset নেই, docker/snap নেই; LLVM-সহ source build unreasonable |
| PANDA | Emulation | ✅ | ⚠️ `pandare` 1.8.85 pip interface install+import হয়েছে; core .deb (44 MB) download হলেও ৯৬টা নতুন dependency লাগায় install করা হয়নি |
| Pyrebox | Emulation | ✅ | ❌ PyPI-তে নেই; QEMU fork build + Python 2 যুগের dependency + Windows guest image লাগে — এই VM-এ unreasonable |
| Pin | Instrumentation | ✅ | ⚠️ 3.18 Intel থেকে download+extract হয়েছে, কিন্তু `pin -version` চালাতে গিয়ে VM-এ `Bad system call` (seccomp বাধা) |
| strace | Call tracing | ✅ | ✅ 6.8 আগে থেকেই installed, version যাচাই; IDM trace করা হয়নি |
| ltrace | Call tracing | ✅ | ✅ 0.7.3 apt install, version যাচাই; IDM trace করা হয়নি |

## 📌 সারাংশ

- ✅ **Install + version/import যাচাই সফল (৯):** RetDec, Triton, DynamoRIO, Qiling, AFL++, Valgrind, strace, ltrace + PANDA-র Python interface
- ⚠️ **আংশিক (২):** PANDA core (dependency ভারী), Pin (VM seccomp-এ execution বাধা)
- ❌ **হয়নি, কারণসহ (৪):** Snowman (archived/খালি repo), Manticore (pysha3 build fail), KLEE (package নেই, LLVM build ভারী), Pyrebox (QEMU fork + guest image)
- 🚫 **ইচ্ছা করে করা হয়নি:** IDM binary decompile/emulate/fuzz/trace/instrument — clean-room নিয়ম ও dynamic নিষেধ অনুযায়ী। এই toolগুলো JDM-এর নিজের binary test-এ পরে কাজে লাগবে (fuzzing, symbolic, emulation)।

## 🗂️ Artifact

- Tool ও log: `study/study14/` (venv-এ Qiling/Triton/PANDA interface, RetDec/DynamoRIO/Pin extracted; বড় archive মুছে দেওয়া হয়েছে, মোট ~2.8 GB — দরকার না হলে মুছে ফেলা যায়)
- Log file: `qiling.log`, `manticore.log`, `triton.log`, `pandare.log`, `apt-valgrind-ltrace.log`, `panda-dryrun.log`, `retdec-version.log`, `dynamorio-version.log`, `pin-version.log`
