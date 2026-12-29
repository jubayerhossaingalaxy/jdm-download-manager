# 🧩 Study 03 — PE Structure Analysis (PE-bear style)

> Clean-room study slice 3/10 · Jubayer Download Manager
> Method: uploaded zip (`Internet_Download_Manager_0_8imj.zip`, 189 entries) থেকে PE header/section/data-directory **metadata only** parse (Python `struct` + `pefile` 2024.8.26, in-memory)। কোনো exe/dll/sys **চালানো হয়নি**, কোনো resource/icon/bitmap **extract বা copy করা হয়নি** — শুধু count আর আকার। License bypass বিশ্লেষণ করা হয়নি।

চিহ্ন: ✅ Observed (header থেকে সরাসরি) · 🔍 Inference (গঠন থেকে অনুমান) · 🦀 Our design (JDM-এর সিদ্ধান্ত)

---

## 📊 এক নজরে

| বিষয় | ফল |
|---|---|
| মোট PE file | **42** (8 exe, 29 dll, 5 sys driver) ✅ |
| Architecture | x86 **27**, x64 **14**, ARM64 **1** (`idmwfpAA.sys`) ✅ |
| Subsystem | Windows GUI **35**, Native/driver **5**, Console **2** (`idmftype` জোড়া) ✅ |
| Signed (certificate directory আছে) | **40/42** ✅ |
| Resource section (`.rsrc`) | **42/42** সবারই আছে ✅ |
| ASLR (`DYNAMIC_BASE`) | 36/42 ✅ |
| NX/DEP (`NX_COMPAT`) | 32/42 ✅ |
| Control Flow Guard | মাত্র 1/42 (`oldjsproxy.dll`) ✅ |
| CLR/.NET directory | **0/42** — পুরোপুরি native, .NET নয় ✅ |
| TLS directory | শুধু `IDMVMPrs` জোড়ায় ✅ |

---

## 🗂️ সব PE file — header table

| File | Size | Arch | Subsystem | Sections | `.rsrc` | Signed |
|---|---:|---|---|---:|---:|---|
| IDMan.exe | 6,726,656 | x86 | GUI | 5 | 2,283,864 | ❌ |
| libcrypto.dll | 1,798,512 | x86 | GUI | 5 | 960 | ✅ |
| idmcchandler7_64.dll | 753,976 | x64 | GUI | 6 | 1,628 | ✅ |
| IDMIECC64.dll | 672,680 | x64 | GUI | 6 | 5,560 | ✅ |
| IDMNetMon64.dll | 627,568 | x64 | GUI | 6 | 1,336 | ✅ |
| IDMNetMon.dll | 537,968 | x86 | GUI | 5 | 1,336 | ✅ |
| IDMGrHlp.exe | 519,992 | x86 | GUI | 5 | 116,792 | ✅ |
| IDMIECC.dll | 475,048 | x86 | GUI | 5 | 5,560 | ✅ |
| idmcchandler2_64.dll | 461,848 | x64 | GUI | 6 | 1,880 | ✅ |
| idmindex.dll | 437,272 | x86 | GUI | 5 | 1,664 | ✅ |
| IDMVMPrs64.dll | 410,568 | x64 | GUI | 6 | 1,336 | ✅ |
| idmcchandler7.dll | 405,304 | x86 | GUI | 5 | 1,628 | ✅ |
| IEMonitor.exe | 384,312 | x86 | GUI | 5 | 32,188 | ✅ |
| libssl.dll | 380,272 | x86 | GUI | 5 | 952 | ✅ |
| IDMVMPrs.dll | 337,216 | x86 | GUI | 5 | 1,328 | ✅ |
| idmcchandler2.dll | 333,848 | x86 | GUI | 5 | 1,628 | ✅ |
| idmbrbtn64.dll | 244,080 | x64 | GUI | 6 | 161,528 | ✅ |
| idmbrbtn.dll | 232,304 | x86 | GUI | 5 | 161,528 | ✅ |
| idmtdi64.sys | 231,776 | x64 | Native | 8 | 912 | ✅ |
| downlWithIDM.dll | 202,552 | x86 | GUI | 5 | 26,912 | ✅ |
| idmwfp64.sys | 187,064 | x64 | Native | 8 | 912 | ✅ |
| idmwfpAA.sys | 187,064 | ARM64 | Native | 8 | 912 | ✅ |
| Uninstall.exe | 167,280 | x86 | GUI | 4 | 48,336 | ✅ |
| downlWithIDM64.dll | 159,288 | x64 | GUI | 6 | 27,164 | ✅ |
| idmwfp32.sys | 157,368 | x86 | Native | 7 | 912 | ✅ |
| idmBroker.exe | 156,984 | x86 | GUI | 5 | 7,220 | ✅ |
| idmtdi32.sys | 144,960 | x86 | Native | 7 | 912 | ✅ |
| idmmzcc7_64.dll | 107,320 | x64 | GUI | 6 | 1,652 | ✅ |
| IDMGetAll64.dll | 95,800 | x64 | GUI | 6 | 4,564 | ✅ |
| idmfsa.dll | 92,416 | x86 | GUI | 6 | 6,552 | ✅ |
| IDMGetAll.dll | 75,576 | x86 | GUI | 5 | 4,312 | ✅ |
| MediumILStart.exe | 53,000 | x86 | GUI | 5 | 1,972 | ✅ |
| IDMFType64.dll | 52,240 | x64 | Console | 6 | 1,572 | ✅ |
| oldjsproxy.dll | 45,568 | x86 | GUI | 7 | 1,000 | ❌ |
| idmftype.dll | 43,976 | x86 | Console | 5 | 1,572 | ✅ |
| IDMMsgHost.exe | 39,168 | x86 | GUI | 5 | 1,584 | ✅ |
| IDMShellExt64.dll | 37,632 | x64 | GUI | 6 | 1,576 | ✅ |
| IDMShellExt.dll | 34,496 | x86 | GUI | 5 | 1,568 | ✅ |
| idmmkb.dll | 34,104 | x86 | GUI | 5 | 1,704 | ✅ |
| IDMIntegrator64.exe | 27,864 | x64 | GUI | 6 | 3,072 | ✅ |
| idmmzcc7.dll | 27,672 | x86 | GUI | 5 | 1,660 | ✅ |
| idmvs.dll | 21,248 | x86 | GUI | 5 | 1,772 | ✅ |

> ⚠️ `IDMan.exe`-এ certificate directory নেই (unsigned) আর `oldjsproxy.dll`-ও unsigned — বাকি 40টা signed। এই zip-এর main exe আসল signed build নাও হতে পারে; আমরা শুধু গঠন দেখেছি, এর বেশি কিছু নয়। ✅

---

## 🧱 Section গঠন

সাধারণ pattern (MSVC linker-এর চেনা ছাপ) ✅:

```text
x86 DLL/EXE : .text  .rdata  .data  .rsrc  .reloc          (5 section)
x64 DLL/EXE : .text  .rdata  .data  .pdata  .rsrc  .reloc  (6 section, .pdata = exception unwind table)
Driver .sys : .text  .rdata  .data  [.pdata]  PAGE  INIT  .rsrc  .reloc  (7–8 section)
```

- Section নামের হিসাব: `.text` 42, `.data` 42, `.rsrc` 42, `.rdata` 41, `.reloc` 41, `.pdata` 15, `PAGE`/`INIT` 5 করে (শুধু driver-এ — pageable আর init-only code আলাদা রাখা kernel রীতি) ✅
- ব্যতিক্রম: `idmfsa.dll`-এ `.orpc`, `oldjsproxy.dll`-এ `.wpp_sf`/`.idata`/`.didat` (পুরনো আমলের build-এর ছাপ), `Uninstall.exe`-তে মাত্র 4 section, `.reloc` নেই 🔍
- কোনো অচেনা/packer-ধাঁচের section নাম নেই (UPX/Themida জাতীয় কিছু নয়) — binary গুলো packed নয় 🔍

## 🎨 Resource হিসাব (count only, extract নয়)

`IDMan.exe`-র `.rsrc` 2.28 MB — পুরো file-এর প্রায় এক-তৃতীয়াংশ। Resource leaf মোট **437** ✅:

| Type | অর্থ | Count |
|---|---|---:|
| 2 | Bitmap | 174 |
| 5 | Dialog | 106 |
| 3 | Icon | 48 |
| 6 | String table | 37 |
| 14 | Icon group | 24 |
| 1 | Cursor | 16 |
| 12 | Cursor group | 15 |
| 4 | Menu | 2 |
| 16 / 23 / 24 | Version / HTML / Manifest | 1 করে |
| 240 / 241 | Custom type | 3 করে |
| named | Named resource | 1 |

- 🔍 106টা dialog + 174টা bitmap মানে UI-র বড় অংশ Win32 resource dialog দিয়েই বানানো — custom-drawn web UI নয়, classic native পথ।
- `IDMGrHlp.exe` (site grabber): 64 resource leaf, dialog 4, string 13 ✅
- `idmBroker.exe`: মাত্র 6 leaf (string/version/manifest) — UI প্রায় নেই, পেছনের কাজের process 🔍
- `IDMMsgHost.exe`: মাত্র 2 leaf (version + manifest) — খাঁটি native-messaging সেতু, UI শূন্য ✅
- `idmbrbtn` জোড়ার `.rsrc` দুটোতেই হুবহু 161,528 byte — video button-এর ছবি দুই architecture-এ একই resource ভাগ করে 🔍

## 🔌 Import ছাপ (কয়েকটা মূল file)

| File | Import করা DLL |
|---|---|
| IDMan.exe | KERNEL32, USER32, GDI32, COMDLG32, ADVAPI32, COMCTL32, SHLWAPI |
| IDMGrHlp.exe | WININET, urlmon, ole32/OLEAUT32, SHELL32 + UI DLL |
| idmBroker.exe | KERNEL32, USER32, GDI32, ADVAPI32, ole32/OLEAUT32 |
| IDMMsgHost.exe | msvcrt, KERNEL32, ADVAPI32, ole32/OLEAUT32 |

- ✅ Main exe সরাসরি কোনো network DLL (WININET/WS2_32) import করে না — network হয় runtime-এ load হয়, নয়তো আলাদা module-এ। Delay-import directory আছে main exe, grabber, IEMonitor, idmmkb, oldjsproxy-তে।
- 🔍 COM (ole32) প্রায় সব helper-এ — browser/shell integration COM দিয়েই।
- ✅ `IDMMsgHost.exe` msvcrt-নির্ভর ছোট (39 KB) — native messaging host হালকা রাখা হয়েছে।

## 🛡️ Security flag

- ASLR 36/42, NX 32/42 — আধুনিক build-এ সাধারণ, কিন্তু কয়েকটা পুরনো DLL-এ (cchandler, index, mzcc7, idmvs, idmfsa) ASLR/NX দুটোই অনুপস্থিত ✅
- CFG মাত্র 1টায় — এই সুরক্ষা IDM প্রায় ব্যবহারই করেনি ✅
- Driver 5টাই signed, WFP জোড়া + ARM64 variant-এর আকার হুবহু সমান (187,064) ✅

## 🦀 JDM-এর জন্য শিক্ষা

1. **Modular ভাগই শক্তি**: 42টা ছোট PE, প্রতিটা এক কাজের — main app, broker, msg host, shell ext, video parser আলাদা। JDM-ও একই ভাগ রাখবে (full tree-তে ঠিক করা আছে)।
2. **Main exe x86, helper x64 জোড়া**: browser-এর দুই architecture-এ ঢুকতে DLL জোড়া লাগে। JDM-এ extension + native messaging মূল পথ, তাই DLL জোড়ার বোঝা কমবে; shell extension-এর জন্য x64-ই যথেষ্ট 🔍
3. **UI resource-ভারী**: dialog/bitmap resource-এই UI। JDM Rust + Direct2D custom UI — resource ছোট থাকবে, icon/bitmap নিজের আঁকা।
4. **Unsigned main exe সতর্কতা**: signing ছাড়া SmartScreen/antivirus ঝামেলা — JDM-এ SignPath জাতীয় free signing পরিকল্পনায় রাখা।
5. **Security flag পুরো**: ASLR + NX + CFG সব binary-তে default চালু রাখা (Rust/MSVC toolchain-এ সহজ) — IDM-এর পুরনো DLL-এর ঘাটতি আমরা রাখব না।
6. **Driver আলাদা ও signed**: IDM-এর নিজের TDI/WFP driver-এর বদলে JDM-এ WinDivert signed driver mandatory (user সিদ্ধান্ত, 2026-12-29)।

## ❓ অজানা রয়ে গেল

- Runtime-এ কোন DLL load হয় (delay-load/network module) — Windows-এ চালিয়ে Process Monitor ছাড়া নিশ্চিত নয়।
- Resource dialog-গুলোর আসল layout — extract/copy করা হয়নি, করবও না; UI flow আচরণ দেখে শিখতে হবে।
- Timestamp কয়েকটায় ভবিষ্যতের তারিখ দেখায় — build reproducibility/zip-এর উৎস নিয়ে নিশ্চিত সিদ্ধান্ত দেওয়া যাচ্ছে না, শুধু পর্যবেক্ষণ।
