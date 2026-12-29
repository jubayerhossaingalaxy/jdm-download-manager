#!/usr/bin/env python3
"""Render own SVG icons (resources/icons/*.svg) to premultiplied BGRA
bitmaps embedded by the Win32 UI, plus a contact-sheet preview PNG.

Requires: cairosvg, Pillow. Run from repo root:
    python3 scripts/render-icons.py
"""
import io
import pathlib

import cairosvg
from PIL import Image, ImageDraw

ROOT = pathlib.Path(__file__).resolve().parent.parent
ICONS = ROOT / "resources" / "icons"
RENDERED = ICONS / "rendered"


def render(svg: pathlib.Path, size: int) -> Image.Image:
    png = cairosvg.svg2png(url=str(svg), output_width=size, output_height=size)
    return Image.open(io.BytesIO(png)).convert("RGBA")


def write_bgra(img: Image.Image, dest: pathlib.Path) -> None:
    """Premultiplied BGRA, top-down — what GDI AlphaBlend AC_SRC_ALPHA
    and 32bpp image lists expect."""
    px = img.load()
    out = bytearray()
    for y in range(img.height):
        for x in range(img.width):
            r, g, b, a = px[x, y]
            out += bytes((b * a // 255, g * a // 255, r * a // 255, a))
    dest.write_bytes(bytes(out))


def main() -> None:
    RENDERED.mkdir(parents=True, exist_ok=True)
    svgs = sorted(ICONS.glob("*.svg"))
    for svg in svgs:
        size = 38 if svg.name.startswith("toolbar-") else 16
        write_bgra(render(svg, size), RENDERED / f"{svg.stem}-{size}.bgra")

    # Contact sheet: every icon big, labelled, on light + dark halves.
    cols, cell, label_h = 6, 120, 22
    rows = (len(svgs) + cols - 1) // cols
    sheet = Image.new("RGB", (cols * cell, rows * (cell + label_h)), "#FFFFFF")
    draw = ImageDraw.Draw(sheet)
    for i, svg in enumerate(svgs):
        x, y = (i % cols) * cell, (i // cols) * (cell + label_h)
        if i % 2:
            draw.rectangle([x, y, x + cell, y + cell], fill="#2B2B2B")
        icon = render(svg, 84)
        sheet.paste(icon, (x + (cell - 84) // 2, y + 14), icon)
        draw.text((x + 6, y + cell + 4), svg.stem, fill="#111111")
    sheet.save(ICONS / "contact-sheet.png")
    print(f"{len(svgs)} icons rendered, contact sheet {sheet.size}")


if __name__ == "__main__":
    main()
