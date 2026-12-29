#!/usr/bin/env python3
"""Draw JDM's own toolbar (36px) and tree (16px) icons as SVG.

Own clean-room artwork: thin-outline, pastel-fill style observed in the
owner's IDM references (silhouette + colour family only; no IDM assets
are copied). Writes resources/icons/toolbar/<name>.svg and
resources/icons/tree-<name>.svg, then scripts/render-icons.py turns
them into the embedded .bgra bitmaps.

Usage: python3 scripts/draw-icons.py
"""
import math
import pathlib

ROOT = pathlib.Path(__file__).resolve().parent.parent
TOOLBAR_DIR = ROOT / "resources" / "icons" / "toolbar"
ICONS = ROOT / "resources" / "icons"

SVG = '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {n} {n}" width="{n}" height="{n}">{body}</svg>'


def svg(n, body):
    return SVG.format(n=n, body=body)


def gear_path(cx, cy, r_out, r_in, teeth, tooth_w):
    """Closed gear outline: `teeth` rectangular teeth on a ring."""
    pts = []
    step = 2 * math.pi / teeth
    half = tooth_w / 2
    for i in range(teeth):
        a = i * step - math.pi / 2
        for r, da in ((r_in, -half - 0.08), (r_out, -half), (r_out, half), (r_in, half + 0.08)):
            pts.append((cx + r * math.cos(a + da), cy + r * math.sin(a + da)))
    d = "M%.2f %.2f" % pts[0] + "".join("L%.2f %.2f" % p for p in pts[1:]) + "Z"
    return d


def toolbar():
    out = {}
    # Add URL: filled plus, light-green -> teal gradient, green outline.
    out["add-url"] = (
        '<defs><linearGradient id="g" x1="0" y1="0" x2="0" y2="1">'
        '<stop offset="0" stop-color="#9CCFA5"/><stop offset="1" stop-color="#6FA8AE"/>'
        "</linearGradient></defs>"
        '<path d="M13.5 4h9v9.5H32v9h-9.5V32h-9v-9.5H4v-9h9.5z" fill="url(#g)" '
        'stroke="#5C9C78" stroke-width="2" stroke-linejoin="round"/>'
    )
    # Resume: circle + down arrow (enabled colour is our design; the UI
    # greys it out when nothing can resume).
    out["resume"] = (
        '<circle cx="18" cy="18" r="16" fill="none" stroke="#5FA8E0" stroke-width="2.4"/>'
        '<path d="M18 9.5v15.5M11.5 18.5 18 25l6.5-6.5" fill="none" stroke="#5FA8E0" '
        'stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"/>'
    )
    # Stop: circle + rounded square.
    out["stop"] = (
        '<circle cx="18" cy="18" r="16" fill="none" stroke="#E07A9A" stroke-width="2.4"/>'
        '<rect x="12.5" y="12.5" width="11" height="11" rx="1.5" fill="none" stroke="#E07A9A" '
        'stroke-width="2.4"/>'
    )
    # Stop All: raised hand (palm, four fingers, thumb), outline only.
    out["stop-all"] = (
        '<path d="M8.5 21V8a2.6 2.6 0 0 1 5.2 0v9M13.7 17V5.5a2.6 2.6 0 0 1 5.2 0V17'
        'M18.9 17V7a2.6 2.6 0 0 1 5.2 0v10M24.1 17v-7a2.6 2.6 0 0 1 5.2 0v12'
        'c0 7.2-4.2 12.5-11.3 12.5h-1.6c-3.8 0-6.8-1.9-8.6-5.4l-2.6-5'
        'a2.6 2.6 0 0 1 4.6-2.4l2.5 4.3V21" fill="none" stroke="#E09A5A" stroke-width="2.2" '
        'stroke-linecap="round" stroke-linejoin="round"/>'
    )
    # Delete: trash can outline with two inner lines.
    trash = (
        '<path d="M5 9.5h26M14 9.5V6a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v3.5M7.5 9.5 9 30.5a2 2 0 0 0 2 2h14'
        'a2 2 0 0 0 2-2l1.5-21" fill="none" stroke="{c}" stroke-width="2.2" stroke-linejoin="round"/>'
    )
    out["delete"] = trash.format(c="#7F8FB3") + (
        '<path d="M14 16v10.5M22 16v10.5" stroke="#7F8FB3" stroke-width="2.2" stroke-linecap="round"/>'
    )
    # Delete Completed: pink can, purple handle, check mark inside.
    out["delete-completed"] = (
        '<path d="M14 9.5V6a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v3.5" fill="none" stroke="#9F659E" '
        'stroke-width="2.2" stroke-linecap="round"/>'
        '<path d="M5 9.5h26M7.5 9.5 9 30.5a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2l1.5-21" fill="none" '
        'stroke="#CC5889" stroke-width="2.2" stroke-linejoin="round"/>'
        '<path d="M13 20l3.5 3.5 6.5-8" fill="none" stroke="#CC5889" stroke-width="2.4" '
        'stroke-linecap="round" stroke-linejoin="round"/>'
    )
    # Options: eight-tooth gear outline (indigo) + lighter inner ring.
    out["options"] = (
        '<path d="%s" fill="none" stroke="#6976BB" stroke-width="2.2" stroke-linejoin="round"/>' % gear_path(18, 18, 16.5, 12.6, 8, 5.6)
        + '<circle cx="18" cy="18" r="5" fill="none" stroke="#8678CF" stroke-width="2.2"/>'
    )
    # Scheduler: alarm clock, purple body, pink bells and legs.
    out["scheduler"] = (
        '<circle cx="18" cy="20" r="13" fill="none" stroke="#9F7ADF" stroke-width="2.2"/>'
        '<path d="M14.5 20.5l3 2.5 5.5-7" fill="none" stroke="#9F7ADF" stroke-width="2.2" '
        'stroke-linecap="round" stroke-linejoin="round"/>'
        '<path d="M3.5 10a8 8 0 0 1 8.5-7M32.5 10a8 8 0 0 0-8.5-7M18 4.5V3" fill="none" '
        'stroke="#B08799" stroke-width="2.6" stroke-linecap="round"/>'
        '<path d="M9.5 30.5 7 33.5M26.5 30.5l2.5 3" fill="none" stroke="#9F7ADF" stroke-width="2.2" '
        'stroke-linecap="round"/>'
    )

    def pages(front, inner):
        return (
            # Back page: only the visible L-shaped part (theme-independent).
            '<path d="M29 9V7a2.5 2.5 0 0 0-2.5-2.5h-20A2.5 2.5 0 0 0 4 7v20a2.5 2.5 0 0 0 2.5 2.5H10" '
            'fill="none" stroke="#83A3DC" stroke-width="2.2" stroke-linejoin="round"/>'
            # Front page.
            '<rect x="10" y="8.5" width="22" height="25.5" rx="2.5" fill="none" stroke="%s" '
            'stroke-width="2.2" stroke-linejoin="round"/>' % front + inner
        )

    out["start-queue"] = pages(
        "#83B4A3",
        '<path d="M21 15.5v12M16 22.5l5 5 5-5" fill="none" stroke="#83B4A3" stroke-width="2.2" '
        'stroke-linecap="round" stroke-linejoin="round"/>',
    )
    out["stop-queue"] = pages(
        "#9C86AE",
        '<rect x="17.5" y="19" width="8" height="8" rx="1" fill="#9C86AE"/>',
    )
    # Tell a Friend: thumbs-up hand, periwinkle outline, light cuff.
    out["tell-a-friend"] = (
        '<rect x="3" y="16" width="6.5" height="15.5" rx="1" fill="#D0D2DE" stroke="#8992CF" '
        'stroke-width="2" stroke-linejoin="round"/>'
        '<path d="M12.5 31V16.5c0-1.5 1.5-3.5 2.5-5.5l2.5-7a2.6 2.6 0 0 1 5 1.2V12h7a3 3 0 0 1 3 3.6'
        'l-2.3 11.4a3 3 0 0 1-3 2.5h-14.7z" fill="none" stroke="#8992CF" stroke-width="2.2" '
        'stroke-linejoin="round"/>'
    )
    return out


def folder(fill="#FFF9AD", stroke="#91782D", extra=""):
    """Closed 16px folder path + optional badge drawn on top."""
    return (
        '<path d="M1.5 4.5a1 1 0 0 1 1-1h4.2l1.5 2h6.3a1 1 0 0 1 1 1v6.5a1 1 0 0 1-1 1h-12a1 1 0 0 1-1-1z" '
        'fill="%s" stroke="%s" stroke-width="1" stroke-linejoin="round"/>' % (fill, stroke) + extra
    )


def tree():
    out = {}
    out["all-downloads"] = (
        # Open folder: back panel + tilted front flap.
        '<path d="M1.5 4.5a1 1 0 0 1 1-1h4.2l1.5 2h6.3a1 1 0 0 1 1 1v6.5a1 1 0 0 1-1 1h-12a1 1 0 0 1-1-1z" '
        'fill="#E8C86A" stroke="#91782D" stroke-width="1" stroke-linejoin="round"/>'
        '<path d="M1.5 13.5l2.6-5.5h11.4l-2.6 5.5z" fill="#FFF9A8" stroke="#91782D" stroke-width="1" '
        'stroke-linejoin="round"/>'
    )
    out["compressed"] = (
        '<rect x="5" y="1.5" width="6" height="13" rx="1" fill="#F3E6B8" stroke="#8B6B2A" stroke-width="1"/>'
        '<path d="M8 3v1.5M8 6v1.5M8 9v1.5" stroke="#8B6B2A" stroke-width="1.2" stroke-linecap="round"/>'
        '<circle cx="8" cy="12.3" r="1.1" fill="none" stroke="#8B6B2A" stroke-width="0.9"/>'
    )
    out["documents"] = (
        '<path d="M3.5 1.5h6l3 3v10h-9z" fill="#F4F9FD" stroke="#B3B7C0" stroke-width="1" stroke-linejoin="round"/>'
        '<path d="M9.5 1.5v3h3z" fill="#DCE8F6" stroke="#B3B7C0" stroke-width="1" stroke-linejoin="round"/>'
        '<path d="M5.5 7h5M5.5 9.5h5M5.5 12h3" stroke="#9DB4D2" stroke-width="0.9" stroke-linecap="round"/>'
    )
    out["music"] = (
        '<path d="M4.5 12.5V4l8-1.5V11" fill="none" stroke="#3395E4" stroke-width="1.6" stroke-linejoin="round"/>'
        '<ellipse cx="3.3" cy="12.6" rx="2" ry="1.5" fill="#1268AF"/>'
        '<ellipse cx="11.3" cy="11.1" rx="2" ry="1.5" fill="#1268AF"/>'
    )
    out["programs"] = (
        '<rect x="1.5" y="3.5" width="13" height="10" rx="1" fill="#EDEAF7" stroke="#6F6F9A" stroke-width="1"/>'
        '<path d="M1.5 4.5a1 1 0 0 1 1-1h11a1 1 0 0 1 1 1v2h-13z" fill="#8E8CC0"/>'
        '<path d="M1.5 6.5h13" stroke="#6F6F9A" stroke-width="0.8"/>'
    )
    out["video"] = (
        '<rect x="2" y="2.5" width="12" height="11" rx="1" fill="#7FC1FF" stroke="#335BA1" stroke-width="1"/>'
        '<rect x="4.5" y="4.5" width="7" height="7" fill="#C9E6FF" stroke="#335BA1" stroke-width="0.8"/>'
        '<path d="M3 4h1M3 6.5h1M3 9h1M3 11.5h1M12 4h1M12 6.5h1M12 9h1M12 11.5h1" stroke="#335BA1" stroke-width="1"/>'
    )
    out["unfinished"] = folder(
        "#FDF9B5", "#C7B65F",
        '<path d="M9.5 6.5v5M7 9l2.5 2.5L12 9" fill="none" stroke="#2A9A1A" stroke-width="2" '
        'stroke-linecap="round" stroke-linejoin="round"/>',
    )
    out["finished"] = folder(
        "#FDF9B5", "#C7B65F",
        '<path d="M5.5 10.5l2 2 4-4.5" fill="none" stroke="#2F6FD0" stroke-width="2.2" '
        'stroke-linecap="round" stroke-linejoin="round"/>',
    )
    out["grabber"] = folder(
        "#FDF9B5", "#C7B65F",
        '<circle cx="10.5" cy="10" r="3.6" fill="#6FB6F2" stroke="#1F6FB8" stroke-width="0.9"/>'
        '<path d="M7 10h7M10.5 6.5c-1.5 2-1.5 5 0 7 1.5-2 1.5-5 0-7z" fill="none" stroke="#1F6FB8" stroke-width="0.7"/>',
    )
    out["queues"] = (
        '<path d="M3.5 2.5h4l1.5 2h5.5v6h-11z" fill="#E8C86A" stroke="#91782D" stroke-width="1" stroke-linejoin="round"/>'
        + folder(),
    )
    out["general"] = folder()
    out["queue"] = folder()
    return out


def main():
    TOOLBAR_DIR.mkdir(parents=True, exist_ok=True)
    for name, body in toolbar().items():
        (TOOLBAR_DIR / f"{name}.svg").write_text(svg(36, body))
    for name, body in tree().items():
        (ICONS / f"tree-{name}.svg").write_text(svg(16, body))
    print(f"wrote {len(toolbar())} toolbar + {len(tree())} tree SVGs")


if __name__ == "__main__":
    main()
