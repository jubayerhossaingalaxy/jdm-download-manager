# GEMINI.md — Jubayer Download Manager (JDM)

Gemini-based assistants: start with `AGENTS.md` in this folder. It is the
single rulebook for JDM; this file only points you there so the rules
never drift between tools.

Quick route:

1. Read `AGENTS.md` first — clean-room boundary, honesty rules, and how
   to talk to the owner all live there.
2. Then read `docs/clean-room-engine-spec.md` and
   `docs/study-completeness-audit.md` before changing anything.
3. `CONVENTIONS.md` covers Rust habits, `DESIGN.md` covers the UI, and
   `REVIEW.md` is the delivery checklist.

Non-negotiables, in short (full text in `AGENTS.md`):

- Clean-room only: learn behaviour, write our own code and words. Never
  copy IDM code/assets, and never reverse its serial/license algorithm.
- Report Verified and Not verified separately; no claim without evidence.
- Reply to the owner in Bangla, human-like, step by step, simple words.
- Lists in `Tool | কাজ | Free` table style; folder structures as the
  full colorful tree, never condensed.
- Deliver a Windows installer `.exe` for testing and always state the
  version.
