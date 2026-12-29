#!/usr/bin/env python3
"""JDM visual-regression compare: pixel diff % + SSIM-ish similarity.

Usage:
    python compare.py <screenshot.png> [reference.png]
    python compare.py <screenshot.png> --reference ref.png \
        [--min-similarity 95] [--tolerance 30] [--diff-out diff.png] [--json]
    python compare.py --self-test

Backward compatible with the Phase-2 call `compare.py jdm-main.png`: when no
reference is given it looks for tests/visual/reference-main.png (owner
supplied). Without a reference it reports honestly that similarity was not
measured and exits 0 (baseline capture only) unless --require-reference.

Dependencies: Pillow if available (PNG/JPEG/...). Without Pillow, a pure
stdlib PPM/PGM (P6/P3/P5/P2) reader/writer is used; a PNG without Pillow is
a hard error (exit 2), never a silent pass. No numpy needed.

Metrics (all computed on the overlapping region; size mismatch is reported
and penalises the headline similarity by the overlap/max-area ratio):
  - exact_pct        pixels identical in all channels
  - similarity_pct   pixels whose per-channel abs-diff sum <= tolerance
  - mae / rmse       mean absolute / root-mean-square per-channel error
  - ssim             mean 8x8-block SSIM on grayscale (SSIM-ish, own code)
Only JDM screenshots are compared; no IDM binary or asset is used.
"""
from __future__ import annotations

import argparse
import json
import math
import pathlib
import struct
import sys
import tempfile

Image = tuple[int, int, bytes]  # width, height, RGB bytes (row-major)


# ---------------------------------------------------------------- loading
def _load_with_pillow(path: pathlib.Path) -> Image | None:
    try:
        from PIL import Image as PILImage
    except ImportError:
        return None
    with PILImage.open(path) as im:
        rgb = im.convert("RGB")
        return rgb.width, rgb.height, rgb.tobytes()


def _load_ppm(path: pathlib.Path) -> Image:
    """Pure-stdlib PPM/PGM reader: P6/P3 (colour) and P5/P2 (grey)."""
    data = path.read_bytes()
    tokens: list[bytes] = []
    i, n = 0, len(data)
    while len(tokens) < 4:  # magic, width, height, maxval
        while i < n and data[i : i + 1].isspace():
            i += 1
        if i < n and data[i : i + 1] == b"#":  # comment to end of line
            while i < n and data[i : i + 1] not in b"\r\n":
                i += 1
            continue
        start = i
        while i < n and not data[i : i + 1].isspace():
            i += 1
        tokens.append(data[start:i])
    magic = tokens[0].decode("ascii", "replace")
    if magic not in ("P6", "P3", "P5", "P2"):
        raise ValueError(f"{path}: not a PPM/PGM file (magic {magic!r})")
    width, height, maxval = int(tokens[1]), int(tokens[2]), int(tokens[3])
    if width <= 0 or height <= 0 or not (0 < maxval <= 65535):
        raise ValueError(f"{path}: bad PPM header {width}x{height} max={maxval}")
    channels = 3 if magic in ("P6", "P3") else 1
    count = width * height * channels
    if magic in ("P6", "P5"):  # binary; one whitespace byte after maxval
        i += 1
        raw = data[i:]
        if maxval > 255:
            need = count * 2
            if len(raw) < need:
                raise ValueError(f"{path}: truncated PPM body")
            vals = [v * 255 // maxval for v in struct.unpack(f">{count}H", raw[:need])]
        else:
            if len(raw) < count:
                raise ValueError(f"{path}: truncated PPM body")
            vals = [v * 255 // maxval for v in raw[:count]] if maxval != 255 else list(raw[:count])
    else:  # ascii
        vals = [int(t) * 255 // maxval for t in data[i:].split()[:count]]
        if len(vals) < count:
            raise ValueError(f"{path}: truncated PPM body")
    if channels == 1:
        rgb = bytearray(width * height * 3)
        for px, v in enumerate(vals):
            rgb[px * 3 : px * 3 + 3] = bytes((v, v, v))
        return width, height, bytes(rgb)
    return width, height, bytes(vals)


def load_image(path: pathlib.Path) -> Image:
    img = _load_with_pillow(path)
    if img is not None:
        return img
    if path.suffix.lower() in (".ppm", ".pgm", ".pnm"):
        return _load_ppm(path)
    raise RuntimeError(
        f"{path}: Pillow is not installed and the file is not PPM/PGM; "
        "install Pillow (pip install Pillow) or convert to PPM"
    )


def save_image(path: pathlib.Path, img: Image) -> pathlib.Path:
    """Save image; returns the actual path (may become .ppm w/o Pillow)."""
    width, height, rgb = img
    try:
        from PIL import Image as PILImage
    except ImportError:
        if path.suffix.lower() not in (".ppm", ".pgm", ".pnm"):
            path = path.with_suffix(".ppm")
        path.write_bytes(f"P6\n{width} {height}\n255\n".encode() + rgb)
        return path
    PILImage.frombytes("RGB", (width, height), rgb).save(path)
    return path


# ---------------------------------------------------------------- metrics
def _gray(width: int, height: int, rgb: bytes) -> bytes:
    out = bytearray(width * height)
    for px in range(width * height):
        r, g, b = rgb[px * 3], rgb[px * 3 + 1], rgb[px * 3 + 2]
        out[px] = (299 * r + 587 * g + 114 * b) // 1000
    return bytes(out)


def _block_ssim(wa: int, ha: int, ga: bytes, gb: bytes, block: int = 8) -> float:
    """Mean SSIM over non-overlapping blocks (standard constants, L=255)."""
    c1 = (0.01 * 255) ** 2
    c2 = (0.03 * 255) ** 2
    total, blocks = 0.0, 0
    for by in range(0, ha, block):
        bh = min(block, ha - by)
        for bx in range(0, wa, block):
            bw = min(block, wa - bx)
            n = bw * bh
            sa = sb = saa = sbb = sab = 0
            for y in range(by, by + bh):
                row = y * wa
                for x in range(bx, bx + bw):
                    a, b = ga[row + x], gb[row + x]
                    sa += a; sb += b; saa += a * a; sbb += b * b; sab += a * b
            ma, mb = sa / n, sb / n
            va = max(saa / n - ma * ma, 0.0)
            vb = max(sbb / n - mb * mb, 0.0)
            cov = sab / n - ma * mb
            total += ((2 * ma * mb + c1) * (2 * cov + c2)) / (
                (ma * ma + mb * mb + c1) * (va + vb + c2)
            )
            blocks += 1
    return total / blocks if blocks else 1.0


def compare(a: Image, b: Image, tolerance: int = 30) -> tuple[dict, Image]:
    """Return (metrics, diff image). Diff: red where diff > tolerance."""
    wa, ha, pa = a
    wb, hb, pb = b
    w, h = min(wa, wb), min(ha, hb)
    exact = within = 0
    abs_sum = sq_sum = 0
    diff = bytearray(w * h * 3)
    for y in range(h):
        for x in range(w):
            ia = (y * wa + x) * 3
            ib = (y * wb + x) * 3
            dr = abs(pa[ia] - pb[ib]); dg = abs(pa[ia + 1] - pb[ib + 1]); db = abs(pa[ia + 2] - pb[ib + 2])
            dsum = dr + dg + db
            if dsum == 0:
                exact += 1
            if dsum <= tolerance:
                within += 1
            abs_sum += dsum
            sq_sum += dr * dr + dg * dg + db * db
            o = (y * w + x) * 3
            if dsum > tolerance:
                diff[o : o + 3] = b"\xff\x00\x00"
            else:  # dimmed original so the diff image stays readable
                diff[o] = pa[ia] // 3; diff[o + 1] = pa[ia + 1] // 3; diff[o + 2] = pa[ia + 2] // 3
    pixels = w * h
    area_ratio = pixels / max(wa * ha, wb * hb) if pixels else 0.0
    # grayscale cropped to the overlap for SSIM
    def crop_gray(img: Image) -> bytes:
        iw, ih, rgb = img
        if iw == w and ih == h:
            return _gray(iw, ih, rgb)
        rows = b"".join(rgb[y * iw * 3 : y * iw * 3 + w * 3] for y in range(h))
        return _gray(w, h, rows)

    ssim = _block_ssim(w, h, crop_gray(a), crop_gray(b)) if pixels else 0.0
    metrics = {
        "size_a": [wa, ha],
        "size_b": [wb, hb],
        "overlap": [w, h],
        "size_match": (wa, ha) == (wb, hb),
        "tolerance": tolerance,
        "exact_pct": round(100.0 * exact / pixels, 4) if pixels else 0.0,
        "similarity_pct": round(100.0 * within / pixels * area_ratio, 4) if pixels else 0.0,
        "overlap_similarity_pct": round(100.0 * within / pixels, 4) if pixels else 0.0,
        "diff_pct": round(100.0 - 100.0 * within / pixels * area_ratio, 4) if pixels else 100.0,
        "mae": round(abs_sum / (pixels * 3), 4) if pixels else 0.0,
        "rmse": round(math.sqrt(sq_sum / (pixels * 3)), 4) if pixels else 0.0,
        "ssim": round(ssim, 6),
        "ssim_pct": round(100.0 * ssim, 4),
    }
    return metrics, (w, h, bytes(diff))


# ---------------------------------------------------------------- self-test
def _solid(w: int, h: int, rgb: tuple[int, int, int]) -> Image:
    return w, h, bytes(rgb) * (w * h)


def self_test() -> int:
    checks: list[tuple[str, bool, str]] = []

    def check(name: str, ok: bool, detail: str = "") -> None:
        checks.append((name, ok, detail))

    base = _solid(64, 48, (40, 90, 160))
    m, _ = compare(base, base)
    check("identical: similarity 100%", m["similarity_pct"] == 100.0, str(m))
    check("identical: ssim 1.0", m["ssim"] == 1.0, str(m["ssim"]))
    check("identical: mae 0", m["mae"] == 0.0)

    # half the pixels changed hard -> ~50% similarity, ssim well below 1
    half = bytearray(base[2])
    for px in range(64 * 24):
        half[px * 3 : px * 3 + 3] = b"\xff\xff\xff"
    m, diff = compare(base, (64, 48, bytes(half)))
    check("half-changed: similarity ~50%", abs(m["similarity_pct"] - 50.0) < 0.01, str(m))
    check("half-changed: ssim < 0.9", m["ssim"] < 0.9, str(m["ssim"]))
    check("diff image marks changed px red", diff[2][0:3] == b"\xff\x00\x00")
    check("diff image dims unchanged px", diff[2][-3] == 40 // 3)

    # small noise within tolerance still counts as similar, exact drops
    noisy = bytes(min(255, v + 5) for v in base[2])
    m, _ = compare(base, (64, 48, noisy), tolerance=30)
    check("noise +5/ch: similarity 100% @tol30", m["similarity_pct"] == 100.0, str(m))
    check("noise +5/ch: exact 0%", m["exact_pct"] == 0.0)
    m, _ = compare(base, (64, 48, noisy), tolerance=0)
    check("noise +5/ch: similarity 0% @tol0", m["similarity_pct"] == 0.0)

    # size mismatch penalises headline similarity
    m, _ = compare(base, _solid(32, 48, (40, 90, 160)))
    check("half-width: size_match False", m["size_match"] is False)
    check("half-width: similarity ~50%", abs(m["similarity_pct"] - 50.0) < 0.01, str(m))
    check("half-width: overlap similarity 100%", m["overlap_similarity_pct"] == 100.0)

    with tempfile.TemporaryDirectory() as td:
        td = pathlib.Path(td)
        # PPM fallback round-trip (no Pillow involved in the reader)
        ppm = td / "a.ppm"
        ppm.write_bytes(b"P6\n# comment\n4 2\n255\n" + bytes((10, 20, 30)) * 8)
        check("PPM P6 load", _load_ppm(ppm) == (4, 2, bytes((10, 20, 30)) * 8))
        pgm = td / "g.pgm"
        pgm.write_bytes(b"P5\n2 1\n255\n" + bytes((0, 255)))
        check("PGM P5 load -> RGB", _load_ppm(pgm) == (2, 1, bytes((0, 0, 0, 255, 255, 255))))
        ascii_ppm = td / "b.ppm"
        ascii_ppm.write_text("P3\n1 1\n100\n100 50 0\n")
        check("PPM P3 maxval scaling", _load_ppm(ascii_ppm) == (1, 1, bytes((255, 127, 0))))
        # save/load round-trip through whichever backend is present
        out = td / "roundtrip.png"
        save_image(out, base)
        saved = out if out.exists() else out.with_suffix(".ppm")
        check("save/load round-trip", load_image(saved) == base, str(saved))
        # truncated PPM is an error, not a pass
        bad = td / "bad.ppm"
        bad.write_bytes(b"P6\n4 4\n255\n\x00\x00")
        try:
            _load_ppm(bad)
            check("truncated PPM raises", False)
        except ValueError:
            check("truncated PPM raises", True)

    failed = 0
    for name, ok, detail in checks:
        print(f"{'PASS' if ok else 'FAIL'}  {name}" + (f"  [{detail}]" if detail and not ok else ""))
        failed += 0 if ok else 1
    print(f"compare.py self-test: {len(checks) - failed}/{len(checks)} passed")
    return 1 if failed else 0


# ---------------------------------------------------------------- main
def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("screenshot", nargs="?", default="jdm-main.png")
    ap.add_argument("reference_pos", nargs="?", help="reference image (positional)")
    ap.add_argument("--reference", help="reference image (default: tests/visual/reference-main.png)")
    ap.add_argument("--min-similarity", type=float, default=None,
                    help="fail (exit 1) below this similarity %%")
    ap.add_argument("--min-ssim", type=float, default=None, help="fail below this SSIM (0..1)")
    ap.add_argument("--tolerance", type=int, default=30,
                    help="per-pixel channel-sum tolerance (default 30)")
    ap.add_argument("--diff-out", help="write diff image here (red = changed)")
    ap.add_argument("--require-reference", action="store_true",
                    help="fail instead of baseline-pass when no reference exists")
    ap.add_argument("--json", action="store_true", help="print metrics as JSON")
    ap.add_argument("--self-test", action="store_true", help="run generated-image self-test")
    args = ap.parse_args(argv)

    if args.self_test:
        return self_test()

    shot = pathlib.Path(args.screenshot)
    if not shot.exists():
        print(f"FAIL: screenshot missing {shot}")
        return 1
    ref = pathlib.Path(args.reference or args.reference_pos
                       or "tests/visual/reference-main.png")
    if not ref.exists():
        msg = (f"No owner reference screenshot at {ref}: baseline captured, "
               "similarity = not measured (honest).")
        if args.require_reference:
            print(f"FAIL: {msg}")
            return 1
        print(msg)
        return 0
    try:
        metrics, diff = compare(load_image(shot), load_image(ref), args.tolerance)
    except (RuntimeError, ValueError) as exc:
        print(f"FAIL: {exc}")
        return 2
    if args.diff_out:
        metrics["diff_out"] = str(save_image(pathlib.Path(args.diff_out), diff))
    if args.json:
        print(json.dumps(metrics, indent=2))
    else:
        print(f"visual similarity: {metrics['similarity_pct']:.2f}%  "
              f"(exact {metrics['exact_pct']:.2f}%, diff {metrics['diff_pct']:.2f}%, "
              f"SSIM {metrics['ssim']:.4f} = {metrics['ssim_pct']:.2f}%, "
              f"MAE {metrics['mae']:.2f}, RMSE {metrics['rmse']:.2f}, "
              f"{metrics['overlap'][0]}x{metrics['overlap'][1]}, "
              f"tolerance {args.tolerance}/channel-sum"
              + ("" if metrics["size_match"] else
                 f", SIZE MISMATCH shot={metrics['size_a']} ref={metrics['size_b']}") + ")")
    if args.min_similarity is not None and metrics["similarity_pct"] < args.min_similarity:
        print(f"FAIL: similarity {metrics['similarity_pct']:.2f}% < required {args.min_similarity}%")
        return 1
    if args.min_ssim is not None and metrics["ssim"] < args.min_ssim:
        print(f"FAIL: SSIM {metrics['ssim']:.4f} < required {args.min_ssim}")
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
