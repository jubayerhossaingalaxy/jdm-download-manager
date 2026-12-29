# PRODUCT.md — Jubayer Download Manager (JDM)

What JDM is, who it is for, and what "good" means here. Working rules
for AI assistants live in `AGENTS.md`; this file is the product itself.

## One line

A clean-room, IDM-feel native download manager for Windows — same
familiar shape and flow, our own code, icon, and words, with modern
pieces underneath.

## Who it serves

- Windows users who download large files and videos and want the speed
  and control of a classic segmented download manager.
- First user and tester: the owner, Jubayer Hossain, on Windows 10.
  His install/test is the first real Windows test of every build.

## Product promises

| Promise | What it means |
|---|---|
| Native and light | Rust + Win32/Direct2D/DirectWrite custom UI; no webview, no Slint, no egui; low dependency, small installer |
| Fast the honest way | Range probe first, dynamic segmentation, sparse-file direct write — no temp-chunk assembly, no 99% freeze |
| Familiar feel | Toolbar, categories, download list, progress dialog, scheduler, grabber, tray — IDM-style structure with `jdm` file names |
| Modern underneath | HTTP/3 + HTTP/2 (HTTP/1.1 fallback), rustls TLS 1.3, Brotli + Zstd, MV3 extension + native messaging, SQLite state, HTML help, dark mode, toast notifications, auto-update, x64 + ARM64 |
| Capture everywhere | Browser extension is the main capture path; WinDivert (mandatory, signed driver) plus clipboard cover outside-browser cases |
| No extras he rejected | No yt-dlp, no ffmpeg, no torrent |

## Intentional differences from IDM

- No IE integration (modern browsers only).
- No own kernel driver — signed WinDivert instead.
- No OpenSSL — rustls instead.
- HTML help instead of `.chm`.
- Own licensing design: First name, Last name, Email, Serial key —
  same registration flow, our own algorithm and secret key
  (`docs/jdm-licensing-design.md`).

## Quality bar

- Production-ready means no bugs, no errors, no warnings: tests pass,
  clippy `-D warnings` clean, Windows cross-compile succeeds.
- UI: no overlap, clipping, misalignment, tofu, or duplicate info;
  correct control type per option; every control actually works.
- Honest status: Verified and Not verified reported separately, always.
- Installer: Inno Setup, admin once at install, app runs as a normal
  user, version always stated to the owner.
