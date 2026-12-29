#!/usr/bin/env python3
"""Simulate the JDM main-window client layout from the same constants
win.rs uses (96 DPI) and compare toolbar icon boxes with the owner's
reference screenshots. This is a LAYOUT CHECK, not a Windows screenshot:
fonts are stand-ins (DejaVu Sans) and native controls (tree +/- boxes,
ListView border) are approximated.

Usage: python3 -I preview_layout.py <light.png> <dark.png> <out_dir>
"""
import io
import pathlib
import sys

import cairosvg
import numpy as np
from PIL import Image, ImageDraw, ImageFont

REPO = pathlib.Path(__file__).resolve().parent.parent / "jdm-download-manager"
ICONS = REPO / "resources" / "icons"

# --- constants mirrored from crates/jdm-ui/src/win.rs ---
MENU_H, TOOLBAR_H = 22, 70
ICON_SIZE, ICON_TOP = 36, 7
ROW_H = 17
PANE_X, PANE_W, PANE_HEADER_H, TREE_X, TREE_W, PANE_BOTTOM_MARGIN = 6, 143, 17, 8, 138, 5
TABLE_X, TABLE_RIGHT_MARGIN, TABLE_BOTTOM_MARGIN = 153, 6, 4
COLUMNS = [("File Name", 152), ("Q", 20), ("Size", 75), ("Status", 65), ("Time left", 75),
           ("Transfer rate", 95), ("Last Try", 65), ("Description", 200)]
TOOLBAR = [("add-url", 66), ("resume", 66), ("stop", 66), ("stop-all", 66), ("delete", 66),
           ("delete-completed", 66), ("options", 66), ("scheduler", 66), ("start-queue", 82),
           ("stop-queue", 82), ("tell-a-friend", 66)]
LABELS = ["Add URL", "Resume", "Stop", "Stop All", "Delete", "Delete Completed", "Options",
          "Scheduler", "Start Queue", "Stop Queue", "Tell a Friend"]
DISABLED = {1, 2, 3, 4}
MENU_LABELS = ["Tasks", "File", "Downloads", "View", "Help", "Registration"]
TREE = [("All Downloads", 0, True), ("Compressed", 1, False), ("Documents", 1, False), ("Music", 1, False),
        ("Programs", 1, False), ("Video", 1, False), ("Unfinished", 0, False), ("Finished", 0, False),
        ("Grabber projects", 0, False), ("Queues", 0, False)]
TREE_ICON = {"All Downloads": "all-downloads", "Compressed": "compressed", "Documents": "documents",
             "Music": "music", "Programs": "programs", "Video": "video", "Unfinished": "unfinished",
             "Finished": "finished", "Grabber projects": "grabber", "Queues": "queues"}

PAL = {
    "light": dict(surface="#F0F0F0", menu="#FFFFFF", shadow="#F2F2F2", edge=("#F0F0F0", "#A0A0A0", "#FFFFFF"),
                  text="#000000", muted="#A0A0A0", header="#FFFFFF", body="#FFFFFF", grid="#F0F0F0",
                  hsep="#FFFFFF", pane="#DCDCDC", tree="#FFFFFF", pad=7, menu_x=0, btn_h=18),
    "dark": dict(surface="#393939", menu="#202020", shadow="#202020", edge=("#F0F0F0", "#A0A0A0", "#FFFFFF"),
                 text="#FFFFFF", muted="#A0A0A0", header="#202020", body="#393939", grid="#555555",
                 hsep="#636363", pane="#DCDCDC", tree="#202020", pad=12, menu_x=1, btn_h=19),
}
FONT = "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"
if not pathlib.Path(FONT).exists():
    cands = list(pathlib.Path("/usr/share/fonts").rglob("DejaVuSans.ttf"))
    FONT = str(cands[0]) if cands else FONT


def font(px):
    return ImageFont.truetype(FONT, px)


def icon(path, size):
    png = cairosvg.svg2png(url=str(path), output_width=size, output_height=size)
    return Image.open(io.BytesIO(png)).convert("RGBA")


def grey(im, tone=0xC4):
    out = Image.new("RGBA", im.size, (tone, tone, tone, 0))
    out.putalpha(im.getchannel("A"))
    return out


def render(theme, W=1365, H=705):
    p = PAL[theme]
    f9, f12 = font(12), font(12)
    im = Image.new("RGB", (W, H), p["surface"])
    d = ImageDraw.Draw(im)
    body_y = MENU_H + TOOLBAR_H
    # menu strip
    d.rectangle([0, 0, W, p["btn_h"] - 1], fill=p["menu"])
    d.rectangle([0, p["btn_h"], W, p["btn_h"]], fill=p["shadow"])
    for i, c in enumerate(p["edge"]):
        d.rectangle([0, MENU_H - 3 + i, W, MENU_H - 3 + i], fill=c)
    x = p["menu_x"] + p["pad"]
    for lab in MENU_LABELS:
        bb = d.textbbox((0, 0), lab, font=f9)
        d.text((x, 4), lab, fill=p["text"], font=f9)
        fl = lab[0]
        fb = d.textbbox((0, 0), fl, font=f9)
        d.rectangle([x, 15, x + (fb[2] - fb[0]) - 1, 15], fill=p["text"])
        x += (bb[2] - bb[0]) + 2 * p["pad"]
    # toolbar
    bx = 0
    for i, (name, bw) in enumerate(TOOLBAR):
        part = 66
        ic = icon(ICONS / "toolbar" / f"{name}.svg", ICON_SIZE)
        if i in DISABLED:
            ic = grey(ic)
        cx = bx + part // 2
        im.paste(ic, (cx - ICON_SIZE // 2, MENU_H + ICON_TOP), ic)
        if bw == 82:
            ax, ay = bx + part + 8, MENU_H + 30
            d.polygon([(ax - 3, ay), (ax + 4, ay), (ax, ay + 4)], fill="#282828")
        lab = LABELS[i]
        maxw = part - 6
        while d.textlength(lab, font=f12) > maxw and len(lab) > 1:
            lab = lab[:-4] + "..." if len(lab) > 4 else lab[:-1]
        d.text((bx + part // 2, MENU_H + 52), lab, fill=p["muted"] if i in DISABLED else p["text"],
               font=f12, anchor="mt")
        bx += bw
    # pane
    pane_bottom = H - PANE_BOTTOM_MARGIN
    d.rectangle([PANE_X, body_y, PANE_X + PANE_W - 1, pane_bottom - 1], outline=p["pane"])
    d.text((PANE_X + 5, body_y + 3), "Categories", fill=p["text"], font=f12)
    d.rectangle([PANE_X + PANE_W - 13, body_y + 7, PANE_X + PANE_W - 11, body_y + 9], fill=p["text"])
    d.rectangle([PANE_X + PANE_W - 11, body_y + 7, PANE_X + PANE_W - 9, body_y + 9], fill=p["text"])
    d.rectangle([PANE_X + PANE_W - 15, body_y + 7, PANE_X + PANE_W - 9, body_y + 13], fill=p["pane"])
    # x glyph
    for k in range(2):
        d.line([(PANE_X + PANE_W - 15, body_y + 6), (PANE_X + PANE_W - 9, body_y + 12)], fill=p["text"], width=2)
        d.line([(PANE_X + PANE_W - 9, body_y + 6), (PANE_X + PANE_W - 15, body_y + 12)], fill=p["text"], width=2)
    tree_top = body_y + PANE_HEADER_H + 1
    d.rectangle([TREE_X, tree_top, TREE_X + TREE_W - 1, pane_bottom - 2], fill=p["tree"])
    for r, (lab, level, expanded) in enumerate(TREE):
        y = tree_top + r * ROW_H
        line_x = TREE_X + 11 + level * 20
        for yy in range(y + 4, y + ROW_H - 3, 2):
            d.point((line_x, yy), fill="#6D6D6D")
        if r == 0:
            d.rectangle([TREE_X + 7, y + 2, TREE_X + 15, y + 10], fill=p["tree"], outline="#919191")
            d.line([(TREE_X + 9, y + 6), (TREE_X + 13, y + 6)], fill="#4B63A7")
        icon_x = TREE_X + 22 + level * 20
        ic = icon(ICONS / f"tree-{TREE_ICON[lab]}.svg", 16)
        bg = Image.new("RGBA", (16, 16), p["tree"])
        bg.alpha_composite(ic)
        im.paste(bg.convert("RGB"), (icon_x, y + 1))
        if r == 0:
            d.rectangle([TREE_X + 1, y, TREE_X + TREE_W - 2, y + ROW_H - 1], outline=p["pane"] if theme == "light" else "#444444")
        d.text((icon_x + 20, y + 1), lab, fill=p["text"], font=f12)
    # table
    tw = W - TABLE_X - TABLE_RIGHT_MARGIN
    th = H - body_y - TABLE_BOTTOM_MARGIN
    d.rectangle([TABLE_X, body_y, TABLE_X + tw - 1, body_y + th - 1], outline="#828790")
    cx0 = TABLE_X + 1
    d.rectangle([cx0, body_y + 2, TABLE_X + tw - 2, body_y + 25], fill=p["header"])
    d.line([(cx0, body_y + 1), (TABLE_X + tw - 2, body_y + 1)], fill=p["body"])
    x = cx0
    for title, cw in COLUMNS:
        d.text((x + 5, body_y + 7), title, fill=p["text"], font=f12)
        if x + cw - 1 < cx0 + tw - 2:
            d.line([(x + cw - 1, body_y + 2), (x + cw - 1, body_y + 25)], fill=p["hsep"])
            d.line([(x + cw - 1, body_y + 26), (x + cw - 1, body_y + th - 2)], fill=p["grid"])
        x += cw
    y = body_y + 1 + 25 + ROW_H - 1
    while y < body_y + th - 1:
        d.line([(cx0, y), (TABLE_X + tw - 2, y)], fill=p["grid"])
        y += ROW_H
    return im


def compare(sim, ref_path, theme):
    """Icon/label bounding boxes: simulation vs reference (ref rows are
    client+23 because the reference includes a 23px title bar)."""
    ref = np.asarray(Image.open(ref_path).convert("RGB")).astype(int)
    out = []
    bg = {"light": (0xF0, 0xF0, 0xF0), "dark": (0x39, 0x39, 0x39)}[theme]
    boxes = []
    bx = 0
    for name, bw in TOOLBAR:
        boxes.append((bx, bx + (66 if bw == 82 else bw)))
        bx += bw
    sim_a = np.asarray(sim).astype(int)
    for i, (x0, x1) in enumerate(boxes):
        for label, (sy0, sy1), (ry0, ry1) in (("icon", (MENU_H + 2, MENU_H + 2 + 44), (48, 92)), ("label", (MENU_H + 70, MENU_H + 90), (93, 110))):
            s = sim_a[sy0:sy1, x0:x1]
            r = ref[ry0:ry1, x0:x1]
            sm = np.abs(s - np.array(bg)).sum(2) > 30
            rm = np.abs(r - np.array(bg)).sum(2) > 30
            sx = np.where(sm.any(0))[0]
            rx = np.where(rm.any(0))[0]
            if len(sx) and len(rx):
                out.append((TOOLBAR[i][0], label, (x0 + sx[0], x0 + sx[-1]), (x0 + rx[0], x0 + rx[-1])))
    return out


def main():
    light, dark, out = sys.argv[1:4]
    out = pathlib.Path(out)
    out.mkdir(parents=True, exist_ok=True)
    for theme, ref in (("light", light), ("dark", dark)):
        im = render(theme)
        im.save(out / f"sim-{theme}.png")
        print(f"== {theme}: icon/label x-extents (simulation vs reference) ==")
        for name, kind, s, r in compare(im, ref, theme):
            flag = "" if abs(s[0] - r[0]) <= 3 and abs(s[1] - r[1]) <= 3 else "  <-- differs"
            print(f"  {name:16s} {kind:5s} sim {s[0]:4d}..{s[1]:4d}  ref {r[0]:4d}..{r[1]:4d}{flag}")
    # side-by-side strips for viewing
    L = Image.open(light).convert("RGB").crop((0, 23, 780, 300))
    D = Image.open(dark).convert("RGB").crop((0, 23, 780, 300))
    sl = Image.open(out / "sim-light.png").crop((0, 0, 780, 277))
    sd = Image.open(out / "sim-dark.png").crop((0, 0, 780, 277))
    sheet = Image.new("RGB", (1560, 277 * 2 + 4), "#FF00FF")
    sheet.paste(L, (0, 0))
    sheet.paste(sl, (780, 0))
    sheet.paste(D, (0, 279))
    sheet.paste(sd, (780, 279))
    sheet = sheet.resize((sheet.width * 2, sheet.height * 2), Image.NEAREST)
    sheet.save(out / "side-by-side.png")
    print("wrote", out / "side-by-side.png")


if __name__ == "__main__":
    main()
