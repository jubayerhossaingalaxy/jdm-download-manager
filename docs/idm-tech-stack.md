# 🚀 Internet Download Manager — Tech Stack Analysis

> Folder structure থেকে file ধরে ধরে বিশ্লেষণ

![Native](https://img.shields.io/badge/Native-C%2FC%2B%2B-blue)
![UI](https://img.shields.io/badge/UI-Win32-green)
![TLS](https://img.shields.io/badge/TLS-OpenSSL-orange)
![Driver](https://img.shields.io/badge/Driver-WFP%20%2B%20TDI-red)
![Size](https://img.shields.io/badge/Installer-12%20MB-purple)

---

## 🌳 Full Tree View

```text
C:.
|   IDMan.exe                 <- 🟦 C/C++ Win32 main app
|   libssl.dll                <- 🟧 OpenSSL TLS
|   libcrypto.dll             <- 🟧 OpenSSL crypto
|   Brotli-license.txt        <- 🟨 Brotli compression
|   idmwfp64.sys              <- 🟥 WFP kernel driver
|   idmtdi64.sys              <- 🟥 TDI kernel driver
|   IDMGCExt.crx              <- 🟩 Chrome extension
|   IDMEdgeExt.crx            <- 🟩 Edge extension
|   idmmzcc.xpi               <- 🟩 Firefox extension
|   IDMMsgHost.exe            <- 🟪 Native messaging host
|   idmbrbtn64.dll            <- 🎬 Video download button
|   IDMShellExt64.dll         <- 🖱️ Explorer shell extension
|   IDMGrHlp.exe              <- 🔗 Site grabber helper
|   Uninstall.exe             <- 🗑️ Uninstaller
|
+---Languages                 <- 🌍 .lng language files
|       idm_bn.lng
|       idm_en.lng
|
\---Toolbar                   <- 🎨 Toolbar bitmaps
        3d_large_3.bmp
        3d_small_3.bmp
```

---

## 🧩 Component Map

```mermaid
graph TD
    A[🟦 IDMan.exe<br/>C/C++ Win32] --> B[🟧 OpenSSL<br/>TLS]
    A --> C[🟨 Brotli<br/>Compression]
    A --> D[🟩 Browser Extensions<br/>Chrome Edge Firefox]
    D --> E[🟪 Native Messaging Host]
    A --> F[🟥 Kernel Drivers<br/>WFP + TDI]
    A --> G[🎬 Video Parser]
    A --> H[🔗 Site Grabber]
    A --> I[🌍 Languages]
```

---

## 📊 Stack Summary

| Layer | Technology | Color |
|---|---|---|
| Language | C / C++ | 🟦 Blue |
| UI | Win32 API | 🟩 Green |
| TLS | OpenSSL | 🟧 Orange |
| Compression | Brotli | 🟨 Yellow |
| Browser | Extension + Native Messaging | 🟪 Purple |
| Network | WFP + TDI Kernel Driver | 🟥 Red |
| Data | Binary files + Registry | ⬛ Black |
| Help | CHM | 🟫 Brown |

---

## ⚡ মূল শক্তি

- ✅ Native, কোনো runtime নেই
- ✅ Installer মাত্র **12 MB**
- ✅ Dynamic segmentation, সর্বোচ্চ 32 connection
- ✅ Browser video capture

## ⚠️ দুর্বলতা

- ❌ Temp chunk জোড়া দিতে 99%-এ আটকায়
- ❌ Kernel driver signing লাগে
- ❌ শুধু Windows
- ❌ পুরনো IE অংশ এখনো আছে

---

## 🦀 Rust দিয়ে যমজ বানালে

| IDM | আমাদের Rust Version |
|---|---|
| C/C++ Win32 | Rust + Win32/Direct2D |
| OpenSSL | rustls |
| Kernel Driver | Browser Extension |
| Temp Chunk Stitch | Sparse File Direct Write |
| CHM Help | HTML Help |

> **সারকথা:** দেখতে আর কাজে যমজ, ভেতরে আধুনিক Rust।

---

## 🌲 Original Full Tree

```text
Folder PATH listing
Volume serial number is CA97-8893
C:.
|   Brotli-license.txt
|   defexclist.txt
|   downlWithIDM.dll
|   downlWithIDM64.dll
|   grabber.chm
|   idman.chm
|   IDMan.exe
|   idmantypeinfo.tlb
|   idmbrbtn.dll
|   idmbrbtn64.dll
|   idmBroker.exe
|   idmcchandler2.dll
|   idmcchandler2_64.dll
|   idmcchandler7.dll
|   idmcchandler7_64.dll
|   IDMEdgeExt.crx
|   idmfc.dat
|   idmfsa.dll
|   IDMFType.dat
|   idmftype.dll
|   IDMFType64.dll
|   IDMGCExt.crx
|   IDMGetAll.dll
|   IDMGetAll64.dll
|   IDMGrHlp.exe
|   IDMIECC.dll
|   IDMIECC64.dll
|   idmindex.dll
|   IDMIntegrator64.exe
|   idmmkb.dll
|   IDMMsgHost.exe
|   IDMMsgHost.json
|   IDMMsgHostMoz.json
|   idmmzcc.xpi
|   idmmzcc2.xpi
|   idmmzcc3.xpi
|   idmmzcc7.dll
|   idmmzcc7_64.dll
|   IDMNetMon.dll
|   IDMNetMon64.dll
|   IDMSetup2.log
|   IDMShellExt.dll
|   IDMShellExt64.dll
|   IDMShellExt64.dll.old
|   idmtdi.cat
|   idmtdi.inf
|   idmtdi32.sys
|   idmtdi64.sys
|   IDMVMPrs.dll
|   IDMVMPrs64.dll
|   idmvs.dll
|   idmwfp.cat
|   idmwfp.inf
|   idmwfp32.sys
|   idmwfp64.sys
|   idmwfpAA.sys
|   IEExt.htm
|   IEGetAll.htm
|   IEGetVL.htm
|   IEGetVL2.htm
|   IEMonitor.exe
|   libcrypto.dll
|   libssl.dll
|   license.txt
|   MediumILStart.exe
|   oldjsproxy.dll
|   openssl-license.txt
|   scheduler.chm
|   tips.txt
|   tutor.chm
|   Uninstall.exe
|
+---Languages
|       idm_ar.lng
|       idm_ba.lng
|       idm_be.lng
|       idm_bg.lng
|       idm_chn2.lng
|       idm_cht.lng
|       idm_cz.lng
|       idm_de.lng
|       idm_dk.lng
|       idm_es.lng
|       idm_et.lng
|       idm_fa.lng
|       idm_fi.lng
|       idm_fr.lng
|       idm_ge.lng
|       idm_gr.lng
|       idm_hi.lng
|       idm_hu.lng
|       idm_id.lng
|       idm_it.lng
|       idm_iw.lng
|       idm_jp.lng
|       idm_kr.lng
|       idm_mn.lng
|       idm_my.lng
|       idm_nl.lng
|       idm_no.lng
|       idm_pl.lng
|       idm_pt.lng
|       idm_ptbr.lng
|       idm_ro.lng
|       idm_ru.lng
|       idm_sk.lng
|       idm_sr.lng
|       idm_sw.lng
|       idm_th.lng
|       idm_tr.lng
|       idm_vn.lng
|       inst_al.lng
|       inst_am.lng
|       inst_ar.lng
|       inst_az.lng
|       inst_be.lng
|       inst_bg.lng
|       inst_bn.lng
|       inst_chn.lng
|       inst_cht.lng
|       inst_cz.lng
|       inst_de.lng
|       inst_dk.lng
|       inst_es.lng
|       inst_et.lng
|       inst_fa.lng
|       inst_fi.lng
|       inst_fr.lng
|       inst_ge.lng
|       inst_gr.lng
|       inst_gu.lng
|       inst_hi.lng
|       inst_hu.lng
|       inst_id.lng
|       inst_it.lng
|       inst_iw.lng
|       inst_jp.lng
|       inst_kr.lng
|       inst_lao.lng
|       inst_mm.lng
|       inst_mn.lng
|       inst_my.lng
|       inst_nl.lng
|       inst_pl.lng
|       inst_pt.lng
|       inst_ptbr.lng
|       inst_ru.lng
|       inst_sk.lng
|       inst_sr.lng
|       inst_src.lng
|       inst_th.lng
|       inst_tr.lng
|       inst_ua.lng
|       inst_ug.lng
|       inst_uz.lng
|       inst_vn.lng
|       template.lng
|       template_inst.lng
|       tips_ar.txt
|       tips_chn.txt
|       tips_cht.txt
|       tips_cz.txt
|       tips_de.txt
|       tips_es.txt
|       tips_fa.txt
|       tips_fr.txt
|       tips_gr.txt
|       tips_hu.txt
|       tips_id.txt
|       tips_it.txt
|       tips_iw.txt
|       tips_jp.txt
|       tips_kr.txt
|       tips_nl.txt
|       tips_pl.txt
|       tips_ptbr.txt
|       tips_ru.txt
|       tips_sk.txt
|       tips_th.txt
|       tips_tr.txt
|       tips_vn.txt
|
\---Toolbar
        3d_largeHot_3.bmp
        3d_largeHot_3_hdpi15.bmp
        3d_large_3.bmp
        3d_large_3_hdpi15.bmp
        3d_smallHot_3.bmp
        3d_small_3.bmp
        3d_style_3.tbi
```

---

## 🔍 Capture Methods Comparison

| Method | Driver | Free | Outside Browser | Risk | Verdict |
|---|---|---|---|---|---|
| 🟩 Extension | No | Yes | No | Low | ✅ Main |
| 🟦 WinDivert | Signed ready | Yes | Yes | Medium | ✅ Extra |
| 🟨 Npcap | Signed ready | Limited | Yes | Medium | ⚠️ License |
| 🟪 System Proxy | No | Yes | Partial | Low | ✅ |
| 🟧 Clipboard | No | Yes | Yes | None | ✅ |
| 🩷 Drag & Drop | No | Yes | Yes | None | ✅ |
| ⬜ ETW | No | Yes | Yes | Low | ⚠️ Limited |
| 🟥 DLL Injection | No | Yes | Yes | High | ❌ |
| 🟥 API Hooking | No | Yes | Yes | High | ❌ |
| 🟫 TUN/TAP | Signed needed | Yes | Yes | Medium | ❌ Heavy |
| ⬛ Own Driver | Paid signing | No | Yes | High | ❌ Cost |

> **Decision:** Extension + WinDivert + Clipboard
