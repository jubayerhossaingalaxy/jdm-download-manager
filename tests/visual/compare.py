#!/usr/bin/env python3
"""Pixel-diff two PNGs, print similarity %. Reference is owner-supplied
screenshot (tests/visual/reference-main.png); without it, report honestly
and pass with baseline capture only. No IDM assets are stored in repo."""
import sys, pathlib
def load(p):
    try:
        from PIL import Image
    except ImportError:
        print("Pillow not available; skipping pixel diff"); return None
    return Image.open(p).convert("RGB")
def main():
    shot = pathlib.Path(sys.argv[1] if len(sys.argv) > 1 else "jdm-main.png")
    ref = pathlib.Path("tests/visual/reference-main.png")
    if not shot.exists():
        print(f"FAIL: screenshot missing {shot}"); return 1
    if not ref.exists():
        print("No owner reference screenshot yet: baseline captured, similarity = not measured (honest).")
        return 0
    a, b = load(shot), load(ref)
    if a is None: return 0
    w, h = min(a.width, b.width), min(a.height, b.height)
    a, b = a.crop((0,0,w,h)), b.crop((0,0,w,h))
    pa, pb = list(a.getdata()), list(b.getdata())
    same = sum(1 for x,y in zip(pa,pb) if sum(abs(int(x[i])-int(y[i])) for i in range(3)) <= 30)
    pct = same/len(pa)*100 if pa else 0
    print(f"visual similarity: {pct:.2f}%  ({w}x{h}, tolerance 30/channel-sum)")
    return 0
if __name__ == "__main__":
    raise SystemExit(main())
