#!/usr/bin/env python3
"""Render toolbar/tree SVG icons to premultiplied BGRA bitmaps
embedded by the Win32 UI, plus a contact-sheet preview PNG.

Toolbar icons (resources/icons/toolbar/<name>.svg, 36px, own artwork
from scripts/draw-icons.py) are drawn identically in light and dark
themes like the owner's IDM references; the UI greys them at runtime
for disabled buttons. Tree icons (resources/icons/tree-<name>.svg,
16px) carry their own colours and are composited on the tree
background by the UI. Requires cairosvg + Pillow:
    python3 scripts/render-icons.py
"""
import io
import pathlib

import cairosvg
from PIL import Image, ImageDraw

ROOT = pathlib.Path(__file__).resolve().parent.parent
ICONS = ROOT / "resources" / "icons"
RENDERED = ICONS / "rendered"
TOOLBAR_SIZE = 36  # measured owner reference icon box
TREE_SIZE = 16
# File stem -> embedded bitmap stem (win.rs TOOLBAR order).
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


def render(svg: pathlib.Path, size: int) -> Image.Image:
    png = cairosvg.svg2png(url=str(svg), output_width=size, output_height=size)
    return Image.open(io.BytesIO(png)).convert("RGBA")


def write_bgra(img: Image.Image, dest: pathlib.Path) -> None:
    px = img.load()
    out = bytearray()
    for y in range(img.height):
        for x in range(img.width):
            r, g, b, a = px[x, y]
            out += bytes((b * a // 255, g * a // 255, r * a // 255, a))
    dest.write_bytes(bytes(out))


def grey(img: Image.Image, tone: int = 0xC4) -> Image.Image:
    """Disabled look: flat light grey, alpha preserved (like the UI)."""
    out = Image.new("RGBA", img.size, (tone, tone, tone, 0))
    out.putalpha(img.getchannel("A"))
    return out


def main() -> None:
    RENDERED.mkdir(parents=True, exist_ok=True)
    for old in RENDERED.glob("*.bgra"):
        old.unlink()  # generated set; rebuilt below
    tree = sorted(ICONS.glob("tree-*.svg"))
    for name, stem in TOOLBAR:
        write_bgra(render(ICONS / "toolbar" / f"{name}.svg", TOOLBAR_SIZE), RENDERED / f"{stem}-{TOOLBAR_SIZE}.bgra")
    for svg in tree:
        write_bgra(render(svg, TREE_SIZE), RENDERED / f"{svg.stem}-{TREE_SIZE}.bgra")

    # Contact sheet: toolbar enabled + disabled on light and dark
    # classic strips (#F0F0F0 / #393939, measured), then tree icons.
    cell, label_h = 72, 20
    cols = max(len(TOOLBAR) * 2, len(tree))
    rows = 2 + 1
    sheet = Image.new("RGB", (cols * cell, rows * (cell + label_h)), "#FFFFFF")
    draw = ImageDraw.Draw(sheet)
    for t, bg in enumerate(("#F0F0F0", "#393939")):
        y = t * (cell + label_h)
        draw.rectangle([0, y, cols * cell, y + cell], fill=bg)
        for i, (name, _stem) in enumerate(TOOLBAR):
            icon = render(ICONS / "toolbar" / f"{name}.svg", 48)
            sheet.paste(icon, (i * cell + 12, y + 12), icon)
            draw.text((i * cell + 4, y + cell + 4), name, fill="#111111")
            dis = grey(icon)
            sheet.paste(dis, ((len(TOOLBAR) + i) * cell + 12, y + 12), dis)
    draw.text(((len(TOOLBAR) + 1) * cell, 2 * (cell + label_h) - label_h + 4), "<- disabled", fill="#111111")
    y = 2 * (cell + label_h)
    for i, svg in enumerate(tree):
        icon = render(svg, 48)
        sheet.paste(icon, (i * cell + 12, y + 12), icon)
        draw.text((i * cell + 4, y + cell + 4), svg.stem.replace("tree-", ""), fill="#111111")
    sheet.save(ICONS / "contact-sheet.png")
    print(f"{len(TOOLBAR)} toolbar x {TOOLBAR_SIZE}px + {len(tree)} tree x {TREE_SIZE}px rendered, sheet {sheet.size}")


if __name__ == "__main__":
    main()
