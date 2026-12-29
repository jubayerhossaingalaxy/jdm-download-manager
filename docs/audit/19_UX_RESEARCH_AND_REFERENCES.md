# 19 — UX Research and References

User research in the repository: **none** (no interviews, personas, analytics, or test sessions). No persona, SUS, NPS or interview finding is reported because none exists. The owner's screenshots and two screen recordings are the only user evidence and were used as the design base (see `docs/jdm-ui-measurements-v0.6.6.md`).

Research applied (design judgement, kept separate from evidence):

| Source | What was applied here |
|---|---|
| Nielsen Norman Group — 10 usability heuristics | checklist in `14_USABILITY_AND_HCI_AUDIT.md` |
| Shneiderman — eight golden rules | consistency, informative feedback, error prevention, reversal (Redownload confirm) |
| Fitts's law / Hick's law | 17px rows kept (reference); Downloads menu length flagged |
| WCAG 2.2 AA | `15_ACCESSIBILITY_AUDIT.md` |
| Microsoft Fluent 2 (desktop) / Windows HIG | native controls, system font, dark title bar, 4/8px spacing recommendation |
| W3C design tokens (2025 community report) | token naming proposal in `08_DESIGN_SYSTEM_AUDIT.md` |

Not applied on purpose: Material/iOS/Carbon visual languages (platform-inappropriate for a Win32 app that must feel like the reference), icon library swaps (own icon set is a clean-room requirement).

References: https://www.nngroup.com/articles/ · https://learn.microsoft.com/windows/apps/design/ · https://fluent2.microsoft.design/ · https://www.w3.org/TR/wcag/ · https://www.w3.org/community/reports/design-tokens/CG-FINAL-format-20251028/
