# 🟦 Study 08 — Driver / Network Monitor Design

> Clean-room study slice 8/10 · Jubayer Download Manager (JDM)
> নিয়ম: কোনো IDM exe/dll/sys চালানো হয়নি, driver load করা হয়নি, code copy নয়।
> শুধু folder inventory + PE header/import metadata + INF install metadata থেকে design-level সিদ্ধান্ত।
> চিহ্ন: ✅ Observed (metadata-তে সরাসরি দেখা) · 🔍 Inference (যুক্তিসঙ্গত অনুমান) · 🦀 Our design (JDM-এর নিজের সিদ্ধান্ত)

---

## 1️⃣ ✅ Observed — IDM-এর driver/network অংশ

Uploaded install folder (`Internet_Download_Manager_0_8imj.zip`) inventory থেকে:

| File | Size (bytes) | ভূমিকা (metadata থেকে) |
|---|---:|---|
| `IDMNetMon.dll` | 537,968 | User-mode network monitor, 32-bit |
| `IDMNetMon64.dll` | 627,568 | User-mode network monitor, 64-bit |
| `idmwfp32.sys` | 157,368 | WFP kernel driver, 32-bit |
| `idmwfp64.sys` | 187,064 | WFP kernel driver, 64-bit |
| `idmwfpAA.sys` | 187,064 | WFP kernel driver, ARM64 |
| `idmwfp.inf` / `idmwfp.cat` | 2,563 / 13,319 | WFP install + signed catalog |
| `idmtdi32.sys` | 144,960 | TDI kernel driver, 32-bit (legacy) |
| `idmtdi64.sys` | 231,776 | TDI kernel driver, 64-bit (legacy) |
| `idmtdi.inf` / `idmtdi.cat` | 2,166 / 17,569 | TDI install + signed catalog |

### PE import metadata (objdump, static only)

- ✅ `IDMNetMon.dll` / `IDMNetMon64.dll`: PE32 / PE32+ GUI DLL, subsystem 6.0,
  import — `WS2_32` (Winsock), `PSAPI` (process info), `PROPSYS`, `VERSION`,
  `ADVAPI32` (registry/service), `ole32`/`OLEAUT32` (COM), `USER32`/`GDI32`, `msvcrt`.
- ✅ `idmwfp64.sys`: NT native (subsystem 1), import — `ntoskrnl.exe`, `NDIS.SYS`,
  `fwpkclnt.sys` (WFP kernel client), `NETIO.SYS`.
- ✅ `idmtdi64.sys`: NT native, subsystem 5.2 (পুরনো), import — `ntoskrnl.exe`, `TDI.SYS` মাত্র।

### INF install metadata

- ✅ WFP: `Class=NetService`, driver `%windir%\system32\drivers`-এ copy,
  service type file-system driver, **auto-start**, dependency **BFE**
  (Base Filtering Engine — WFP-এর মূল service), uninstall-এ service stop+delete,
  x86/amd64/arm64 তিন architecture।
- ✅ TDI: kernel driver, **system-start**, x86/amd64 মাত্র, DriverVer পুরনো
  (WFP-এর তুলনায় বহু বছর আগের) — legacy স্তর এখনো bundle করা।

---

## 2️⃣ 🔍 Inference — প্রতিটা অংশের কাজ

- 🔍 **WFP driver (`idmwfp*.sys`)**: Windows Filtering Platform callout driver।
  `fwpkclnt`+`NETIO`+`NDIS` import মানে network stack-এর ভেতরে বসে
  connection/packet স্তরে traffic পর্যবেক্ষণ করে — কোন process, কোন remote
  address/port-এ যুক্ত হচ্ছে, সেটা user-mode-কে জানানোর পথ।
  BFE dependency এই সিদ্ধান্তকে শক্ত করে।
- 🔍 **TDI driver (`idmtdi*.sys`)**: Transport Driver Interface — Vista-র আগের
  যুগের network hook। আধুনিক Windows-এ TDI deprecated; এটা পুরনো
  Windows support-এর জন্য রাখা legacy বোঝা, নতুন design-এ অপ্রয়োজনীয়।
- 🔍 **NetMon DLL (user-mode)**: `WS2_32`+`PSAPI`+`ADVAPI32`+COM মিলিয়ে
  বোঝা যায় — driver থেকে পাওয়া connection তথ্যকে process-এর সঙ্গে মেলানো,
  socket স্তরে পর্যবেক্ষণ, আর মূল app-এর সঙ্গে COM/registry পথে যোগাযোগ
  এই স্তরের কাজ। 32/64 দুটোই আছে, কারণ নজরদারি করা process দুই bitness-এরই হয়।
- 🔍 **সার্বিক শিক্ষা**: IDM-এর capture দুই স্তরে — kernel স্তরে connection
  দেখা (driver), user স্তরে অর্থ বোঝা (NetMon + browser handler)।
  Driver একা download link বের করে না; link-এর অর্থ আসে উপরের স্তর থেকে।

---

## 3️⃣ 🦀 Our design — WinDivert mandatory replacement

User সিদ্ধান্ত (2026-12-29): **WinDivert optional নয়, mandatory** — IDM feel-এর জন্য।
নিজের kernel driver নয় (paid EV signing লাগত), তৈরি signed WinDivert driver bundle হবে।

```text
JubayerDownloadManager/
|   🟦 WinDivert.dll        <- user-mode library (LGPL)
|   🟦 WinDivert64.sys      <- signed kernel driver (mandatory)
|   🟦 WinDivert32.sys      <- signed driver 32
|   🟦 JDMNetMon.dll        <- 🦀 Rust network monitor 32
|   🟦 JDMNetMon64.dll      <- 🦀 Rust network monitor 64
```

### স্তরভাগ (IDM-এর শিক্ষা, নিজের code)

| স্তর | IDM | 🦀 JDM |
|---|---|---|
| Kernel capture | নিজের WFP+TDI driver (signed, paid) | WinDivert signed driver (free, LGPL) |
| User monitor | NetMon DLL (C++) | `JDMNetMon64.dll` (Rust) |
| অর্থ বোঝা | Browser handler + video parser | MV3 extension + native messaging |
| Legacy | TDI + IE অংশ | ❌ নেই — আধুনিক যুগ |

### 🦀 JDMNetMon-এর কাজ

1. WinDivert handle খুলে নির্দিষ্ট filter-এ packet/flow event নেওয়া
   (শুধু নতুন outbound connection-এর metadata — পুরো traffic নয়, performance-এর জন্য)।
2. Connection → process মেলানো (PID, exe path) — IDM-এর PSAPI শিক্ষা, Rust-এ `windows` crate দিয়ে।
3. সম্ভাব্য download হলে মূল app-কে event পাঠানো (named pipe / IPC);
   সিদ্ধান্ত মূল app নেবে, monitor নয়।
4. Exclusion list (`defexclist.txt`) মেনে চলা — নিজের app, system process, user-বাদ দেওয়া app ধরবে না।
5. Packet কখনো আটকে রাখবে না — দেখেই ছেড়ে দেবে (reinjection দ্রুত),
   নইলে পুরো PC-র network ধীর হয়ে যাবে।

### Install / lifecycle

- 🦀 Installer admin permission নেবে (mandatory driver-এর জন্য), IDM-এর মতোই।
- 🦀 Driver service install/start installer করবে; uninstall-এ service stop+delete,
  driver file সরানো — INF metadata থেকে শেখা lifecycle।
- 🦀 Driver load ব্যর্থ হলে app বন্ধ হবে না: extension + clipboard capture দিয়ে
  চলবে, status bar-এ সৎভাবে জানাবে "network monitor off"। Mandatory মানে
  bundle+default-on, ব্যর্থতায় পুরো app অচল নয়।
- 🦀 ARM64: WinDivert-এর ARM64 driver পাওয়া গেলে bundle; না পেলে সেই
  architecture-এ monitor ছাড়া চলবে — IDM-এর `idmwfpAA.sys` শিক্ষা, তবে সীমা সৎভাবে লেখা।

---

## 4️⃣ ⚠️ সৎ সীমা (limits)

- **HTTPS-এর ভেতরের URL দেখা যায় না।** WinDivert packet স্তরে দেখে:
  remote IP/port, কখনো SNI hostname — কিন্তু encrypted HTTP request-এর
  পুরো URL, filename, cookie দেখা যায় না। তাই browser-এর ভেতরের
  download/video capture-এর **মূল পথ extension-ই**; WinDivert-এর কাজ
  browser-এর বাইরের app-এর connection শনাক্ত করা আর সম্ভাব্য download-এর
  ইঙ্গিত দেওয়া। IDM-এর driver-এরও একই সীমা — অর্থ আসে উপরের স্তর থেকে।
- **Admin লাগবে।** Kernel driver load করতে administrator permission বাধ্যতামূলক;
  installer-এ UAC prompt আসবে, IDM-এর মতোই।
- **Antivirus সন্দেহ করতে পারে।** WinDivert বৈধ tool, কিন্তু কিছু malware-ও
  ব্যবহার করে বলে কিছু AV flag করতে পারে। কমানোর পথ: exe code signing
  (free পথ SignPath), পরিষ্কার installer, driver file-এর আসল signature অক্ষত রাখা।
- **Performance ঝুঁকি।** সব packet user-mode-এ টানলে network ধীর হবে।
  তাই filter সংকীর্ণ: শুধু নতুন connection event, payload নয়।
- **LGPL বাধ্যবাধকতা।** WinDivert LGPL — bundle করা যায়, license text রাখতে হবে,
  library বদলানোর সুযোগ user-এর থাকতে হবে (DLL আলাদা file হিসেবেই থাকবে)।
- **Windows-only।** এই স্তর শুধু Windows-এর; অন্য platform-এ extension+clipboard-ই পথ।

---

## 5️⃣ সারকথা

IDM-এর driver স্তর শেখায়: kernel-এ শুধু connection দেখা, অর্থ বোঝা user স্তরে।
JDM সেই গঠনই রাখবে — WinDivert mandatory signed driver + Rust NetMon +
extension মূল capture — TDI/IE legacy ছাড়া, নিজের code-এ, সীমাগুলো সৎভাবে মেনে।
