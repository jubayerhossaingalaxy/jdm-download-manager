# JDM toolbar icons

Own, simple artwork drawn for Jubayer Download Manager (clean-room: no IDM
bitmaps or icons are used or copied). Each button ships in two forms:

- `<name>.bmp` — 32x32, 24-bit BMP the app/installer can load directly.
- `<name>.svg` — the editable vector source for the same drawing.
- `toolbar.bmp` — all buttons side by side in one strip, in this order:
  add, resume, pause, stop, stop_all, delete, download, options,
  scheduler, grabber, start_queue, help.

White is the background colour. To change an icon, edit its SVG, then
re-export a 32x32 24-bit BMP with the same file name (any image editor
works; the current BMPs were generated programmatically from the same
shapes, so they match the SVGs). Keep names unchanged — the UI and the
installer refer to them.
