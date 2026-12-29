# 18 — Content and UX Writing Audit

| Item | Finding | Status |
|---|---|---|
| Clean-room wording | all UI strings are the project's own words; no IDM strings found in the audited files | VERIFIED |
| Menu labels | reference-shaped, clear | VERIFIED |
| Misleading labels | "Hide categories" never becomes "Show categories" (UI-05); "Find Next" reopens the dialog (UI-04); toolbar "Resume/Stop/Delete" enabled without a selection (FN-16) | FAILED |
| Error copy | information icon for errors; no "what to do next" text (FN-15) | FAILED |
| Success copy | "Thank you for registering…" honest about format-only check ✅; "Settings saved, but the start-with-Windows entry could not be updated" ✅ | VERIFIED |
| Placeholder-like text | generic dialogs: "the engine does not report live per-segment state yet", "its own unit", "arrives with the language pack" (UI-10) | FAILED |
| Help | 4 own pages; wrong menu names (UI-03); promises Bangla that the UI does not deliver (FN-11); missing topics: main window, toolbar, shortcuts, Configuration pages, registration, updates, browser extension, themes | PARTIAL |
| Notification copy | balloons: "Download complete", "Download failed", "Queue finished", "Shutdown cancelled", "JDM is still running" ✅; drop target "Added 0 download(s)" (UI-06) | PARTIAL |
| Localization | 140-key `jdm_en.lng`/`jdm_bn.lng` complete and consistent, but unused (FN-11) | FAILED |
| Tone | neutral, action-oriented ✅ | VERIFIED |
| Docs vs app | README v0.1.0, ROADMAP Phase 1, DESIGN.md claims (status bar, DirectWrite, UIA, DPI), PRODUCT.md claims (HTTP/3, Brotli/Zstd, Direct2D/DirectWrite), CONVENTIONS (toolchain pin, DPAPI) | FAILED (DOC-01) |
