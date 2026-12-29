#!/usr/bin/env python3
"""Render toolbar/tree SVG icons to premultiplied BGRA bitmaps
embedded by the Win32 UI, plus a contact-sheet preview PNG.

Toolbar icons are the owner-supplied set in
resources/icons/owner/{dark,light}/ (11 designs, identical geometry,
per-icon colours); dark theme variants render the dark set and light
variants the light set to rendered/toolbar-<name>-38-t<theme>.bgra.
Tree icons carry their own small outline colours. Requires cairosvg
+ Pillow:
    python3 scripts/render-icons.py
"""
import io
import pathlib

import cairosvg
from PIL import Image, ImageDraw

ROOT = pathlib.Path(__file__).resolve().parent.parent
ICONS = ROOT / "resources" / "icons"
RENDERED = ICONS / "rendered"
# Theme accents, must match Palette accents in
# crates/jdm-ui/src/settings.rs (demo variant order).
THEME_ACCENTS = ["#4DA3FF", "#2FA85C", "#B07FE8", "#E8762D", "#1B9AAA"]
THEME_NAMES = ["Dark Blue", "Light Green", "Dark Purple", "Light Orange", "Dark Teal"]
THEME_DARK = [True, False, True, False, True]
# Owner set file stem -> embedded bitmap stem (win.rs order).
TOOLBAR = [
    ("add-url", "toolbar-add-url"),
    ("resume", "toolbar-resume"),
    ("stop", "toolbar-stop"),
    ("stop-all", "toolbar-stop-all"),
    ("delete", "toolbar-delete"),
    ("delete-completed", "toolbar-delete-completed"),
    ("options", "toolbar-options"),
    ("scheduler", "toolbar-scheduler"),
    ("start-queue", "toolbar-start-queue"),
    ("stop-queue", "toolbar-stop-queue"),
    ("tell-a-friend", "toolbar-tell-friend"),
]


def render(svg: pathlib.Path, size: int, accent: str = "#2E7FC2") -> Image.Image:
    text = svg.read_text().replace("currentColor", accent)
    png = cairosvg.svg2png(bytestring=text.encode(), output_width=size, output_height=size)
    return Image.open(io.BytesIO(png)).convert("RGBA")


def write_bgra(img: Image.Image, dest: pathlib.Path) -> None:
    px = img.load()
    out = bytearray()
    for y in range(img.height):
        for x in range(img.width):
            r, g, b, a = px[x, y]
            out += bytes((b * a // 255, g * a // 255, r * a // 255, a))
    dest.write_bytes(bytes(out))


def main() -> None:
    RENDERED.mkdir(parents=True, exist_ok=True)
    tree = sorted(ICONS.glob("tree-*.svg"))
    for name, stem in TOOLBAR:
        for t in range(len(THEME_ACCENTS)):
            folder = "dark" if THEME_DARK[t] else "light"
            svg = ICONS / "owner" / folder / f"{name}.svg"
            write_bgra(render(svg, 38), RENDERED / f"{stem}-38-t{t}.bgra")
    for svg in tree:
        write_bgra(render(svg, 16), RENDERED / f"{svg.stem}-16.bgra")

    # Contact sheet: toolbar row per theme variant (dark/light surface
    # like the demo), then the tree icons.
    cell, label_h = 84, 20
    cols = max(len(TOOLBAR), len(tree))
    rows = len(THEME_ACCENTS) + 1
    sheet = Image.new("RGB", (cols * cell, rows * (cell + label_h)), "#FFFFFF")
    draw = ImageDraw.Draw(sheet)
    for t, accent in enumerate(THEME_ACCENTS):
        y = t * (cell + label_h)
        draw.rectangle([0, y, cols * cell, y + cell], fill="#2B2B2B" if THEME_DARK[t] else "#F7F7F7")
        folder = "dark" if THEME_DARK[t] else "light"
        for i, (name, _stem) in enumerate(TOOLBAR):
            icon = render(ICONS / "owner" / folder / f"{name}.svg", 64)
            sheet.paste(icon, (i * cell + 10, y + 10), icon)
            draw.text((i * cell + 4, y + cell + 4), name, fill="#111111")
        draw.text((4, y + 2), THEME_NAMES[t], fill=accent)
    y = len(THEME_ACCENTS) * (cell + label_h)
    for i, svg in enumerate(tree):
        icon = render(svg, 48)
        sheet.paste(icon, (i * cell + 18, y + 14), icon)
        draw.text((i * cell + 4, y + cell + 4), svg.stem.replace("tree-", ""), fill="#111111")
    sheet.save(ICONS / "contact-sheet.png")
    print(f"{len(TOOLBAR)} toolbar x {len(THEME_ACCENTS)} themes + {len(tree)} tree rendered, sheet {sheet.size}")


if __name__ == "__main__":
    main()
