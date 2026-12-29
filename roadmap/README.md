# roadmap/ — Jubayer Download Manager (JDM)

This folder is only a pointer. The roadmap itself lives in one place so
it cannot drift into two versions.

## Read first

1. [`../AGENTS.md`](../AGENTS.md) — the single rulebook for every AI tool
   in this project, including the current-state section.
2. [`../ROADMAP.md`](../ROADMAP.md) — where JDM stands, what comes next
   in order, what is still unproven until build + owner Windows test,
   and what is not planned.
3. `../docs/clean-room-engine-spec.md` and
   `../docs/study-completeness-audit.md` — the evidence behind the plan.

## How to update the roadmap

- Edit `../ROADMAP.md`, not this file. Keep this folder as a pointer.
- When a phase finishes, move it to the Done table in `../ROADMAP.md`
  and update the current-state section of `../AGENTS.md` in the same
  change.
- Keep unproven items listed as unproven until there is runtime
  evidence; do not mark scheduler, HLS track, connection-ramp, or
  WinDivert behaviour as done from design alone.
- Build approval is the owner's to give; do not claim JDM is built
  until an installer exists and is verified as `../AGENTS.md` requires.

If anything here ever disagrees with `../AGENTS.md` or `../ROADMAP.md`,
those files win.
