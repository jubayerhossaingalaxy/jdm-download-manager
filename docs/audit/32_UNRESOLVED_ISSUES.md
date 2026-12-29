# 32 — Unresolved Issues (end of Stage A)

Everything in `20_FUNCTIONAL_BUG_REPORT.md`, `21`–`24` (all 82 findings, see the register in `33`) is unresolved: Stage A changes no code. Items that cannot be closed by code changes alone:

| ID | Issue | Why open | Required action |
|---|---|---|---|
| BUG-FN-01 | Browser capture never delivers downloads | fix is code (R0) but needs a Windows + extension test | owner approval + Windows run |
| SEC-07 | WinDivert needs elevation; app runs as user | design decision | D2 |
| SEC-04 | Update manifest unsigned | needs a signing key outside the repo | D1 |
| BUG-FN-12 | Serial format-only check | needs the app secret supplied at build time (never committed) | owner decision where the secret comes from |
| BUG-FN-11 | Bangla UI | 140 keys exist; applying them changes every label width | D3 |
| BUG-FN-19 | Dark theme on dialogs/menus | visual target not referenced (owner's recordings show light IDM dialogs) | D4 — owner: should dialogs follow the theme or stay light like the reference? |
| BUG-UI-21 | Possible text clipping | needs Segoe UI metrics on Windows | screenshots |
| NFR-13 | Bangla shaping with GDI | needs Windows screenshot; DirectWrite migration is a big change | screenshots first |
| Installer | never compiled here | ISCC unavailable | CI windows job or owner |
| Advisories | `cargo audit` not run | tool absent | add to CI |
