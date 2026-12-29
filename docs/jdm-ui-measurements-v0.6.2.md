# JDM UI measurements — v0.6.2 (owner references, measured with Pillow)

Tool actually used: **Pillow 10.2.0** (pixel sampling + row/column scans)
on the owner's screenshots. ImageMagick, odiff and pixelmatch are not
installed in this Linux VM; Spy++ / ShareX are Windows-only and cannot
run here. No pixel-diff % is claimed — that needs a real Windows
screenshot of JDM next to the reference (CI plan:
`docs/jdm-ui-ci-test-plan.md`). Icons are own-drawn GDI vector-like
filled shapes in `crates/jdm-ui/src/win.rs` (no reference assets copied).

## Measured (1365×767 screenshots)

| Tool | কাজ | Free |
|---|---|---|
| Dark menu strip | #202020 | ✅ |
| Dark toolbar strip / table body | #393939 | ✅ |
| Dark table header | #202020 | ✅ |
| Dark grid lines | #555555, row pitch 17px (lines at y=158,175,192…) | ✅ |
| Light menu / header / table body | #FFFFFF | ✅ |
| Light toolbar strip | #F0F0F0 | ✅ |
| Light grid lines | #F0F0F0 on white, row pitch 17px | ✅ |
| Dark column separators x | 153, 304, 324, 399, 464, 539, 634, 699, 899 | ✅ |
| Categories pane (reference) | ~140px, header "Categories" + X at right | ✅ |
| Tree default state (light ref) | All Downloads expanded (Compressed/Documents/Music/Programs/Video, no General row); Unfinished/Finished/Grabber projects/Queues collapsed | ✅ |
| Toolbar disabled (light ref) | Resume / Stop / Stop All / Delete greyed | ✅ |
| Queue buttons | small dropdown triangle right of Start/Stop Queue icon | ✅ |

## Applied in v0.6.2 (intentional deviations, owner-ordered)

- Toolbar icons larger (~38px), filled and colourful, own-drawn;
  disabled state greyed by luminance mix.
- Per-button widths so "Delete Completed" shows in full (reference
  ellipsises it; owner rejected truncation).
- Categories pane 196px so "Main download queue" shows in full when
  Queues is expanded (reference truncates it; owner rejected that).
- Status column kept 132px so "Complete (100.0%)" fits.
- Row height 17px, grid/header/body colours as measured, both themes.
