# REVIEW.md — JDM review checklist

Use before merging, delivering, or claiming anything is done.
A change that cannot pass this list is not ready, however small.

## Clean-room and safety

- [ ] No IDM code, decompiled output, strings, icons, bitmaps, language
      or help text copied; behaviour learned, implementation ours.
- [ ] No serial/license reverse engineering, keygen, patch, or bypass
      anywhere in the change or its references.
- [ ] No secret printed or committed (keys, tokens, passwords, personal
      values from logs). Burned keys stay burned.
- [ ] Tests touch temp files/local servers only; no real disk writes,
      no driver load outside the owner's Windows test.
- [ ] Driver/browser registration failures are honest and leave a
      working fallback (extension, clipboard, manual add).

## Correctness

- [ ] Range probe before splitting; single-connection fallback proven.
- [ ] Sparse-file offsets owned per segment; no overlap writes, no
      assembly step, resume survives crash/restart.
- [ ] Connection cap respected (default restrained, max 32); slow or
      stalled connections replaced without losing bytes.
- [ ] State flush batched in SQLite; settings survive upgrade;
      uninstall never deletes downloaded files.
- [ ] Error paths tested: 403/429, size/ETag change, disk full,
      network drop, signed-URL expiry, HLS segment failure.

## Quality gates

- [ ] `cargo test --release` passes; new behaviour has a test.
- [ ] `cargo clippy --all-targets -- -D warnings` clean, Linux and
      Windows targets; `cargo fmt` clean.
- [ ] Windows cross-compile succeeds; installer + portable produced;
      version and file sizes stated.
- [ ] Visible change: before/after screenshots, no overlap/clipping/
      tofu, correct control types, controls actually work. Visual
      regression check per `docs/jdm-ui-ci-test-plan.md`: CI screenshots
      JDM only, side-by-side against the owner's reference, pixel-diff /
      similarity percent reported — no 100% pixel claim without it.
- [ ] Docs updated in the same change: spec, tree files together
      (including `docs/jdm-architecture-tree.txt` when the project
      shape changes), audit numbers if evidence changed.

## Report to the owner

- [ ] Bangla, human-like, step by step, simple words.
- [ ] Bug list format: what it was before → what was fixed.
- [ ] Lists as `Tool | কাজ | Free` tables; trees full and colorful.
- [ ] **Verified** and **Not verified** stated separately; Windows
      behaviour claimed only after his test.
- [ ] Exact test steps for him, and what result to report back.
