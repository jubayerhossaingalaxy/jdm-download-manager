# 26 — Runtime Verification

| Item | Status | Reason |
|---|---|---|
| Launch JDM.exe on Windows | NOT RUN | this audit runs in a Linux sandbox; the owner's PC is the first Windows runtime |
| Open every screen, click every control | NOT RUN | same |
| Keyboard-only walkthrough | NOT RUN | same |
| Theme switching, tray, balloons, sounds | NOT RUN | same |
| Data persistence across restart | NOT RUN | same |
| Installer / uninstaller / upgrade | BLOCKED | Inno Setup compiler not available on Linux |
| Driver (WinDivert) behaviour | BLOCKED | needs Windows + administrator + signed driver |

What exists instead: Windows cross-build succeeds (`28`), Linux unit tests cover the engine and the pure UI logic, and layout simulations render the measured coordinates (`27`). Per the owner's evidence policy, **nothing runtime-related is claimed as verified**.

Required evidence for Stage B completion: for each screen in `04`, a Windows screenshot (dark + light) and a one-line result (opens / controls work / closes), collected with `tests/visual/capture.ps1` or by the owner.
