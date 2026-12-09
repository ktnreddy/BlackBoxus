#!/usr/bin/env python3
"""Builds site-logos.deflate, the brand logos shown next to items.

Two free sets, from their npm packages, unpacked next to each other:

    npm pack @iconify-json/logos@1.2.21 simple-icons@16.39.0
    mkdir logos simple
    tar xzf iconify-json-logos-1.2.21.tgz -C logos
    tar xzf simple-icons-16.39.0.tgz -C simple
    python3 build-site-logos.py logos/package simple/package

1. Full-colour logos from gilbarbara/logos (via Iconify, CC0), the way
   the brands draw them. Where a brand has a square icon and a wide
   wordmark, the icon is used; wordmarks alone are left out.
2. For brands not in that set, the one-colour logo from Simple Icons
   (CC0), drawn the way app icons are: the mark in white (or near-black,
   on a pale colour) on a square of the brand's own colour. Logos with
   share-alike, non-commercial or no-derivatives terms are left out.

The output is deflate-compressed text, one logo per line:

    name <tab> tile <tab> SVG

where tile is "light" (a white tile) or "dark" (for a logo too pale to
see on white). The core draws the SVG with resvg (logos.rs). It also
writes SITE-LOGOS-NOTICE.md with the sources and the logos asking credit.
"""

import json
import re
import sys
import zlib
from pathlib import Path

SIMPLE_OK = {None, "CC0-1.0", "MIT", "Apache-2.0", "BSD-3-Clause", "Unlicense",
             "CC-BY-4.0", "CC-BY-3.0", "CC-BY-2.5"}
CREDIT = {"MIT", "Apache-2.0", "BSD-3-Clause", "CC-BY-4.0", "CC-BY-3.0", "CC-BY-2.5"}
# Things a logo may not contain: text needs fonts, images and scripts are
# never wanted.
UNWANTED = re.compile(r"<(text|image|script|foreignObject|style)\b|href=\"(?!#)", re.I)


def luminance(hex_colour: str) -> float:
    def channel(c: float) -> float:
        return c / 12.92 if c <= 0.03928 else ((c + 0.055) / 1.055) ** 2.4
    r, g, b = (int(hex_colour[i:i + 2], 16) / 255 for i in (0, 2, 4))
    return 0.2126 * channel(r) + 0.7152 * channel(g) + 0.0722 * channel(b)


def colour_logos(pkg: Path) -> dict[str, str]:
    data = json.loads((pkg / "icons.json").read_text())
    width, height = data.get("width", 256), data.get("height", 256)
    icons = data["icons"]
    chosen: dict[str, str] = {}
    for name, icon in icons.items():
        w, h = icon.get("width", width), icon.get("height", height)
        if name.endswith("-icon"):
            brand = name[: -len("-icon")]
        elif f"{name}-icon" in icons:
            continue
        elif 0.75 <= w / h <= 1.34:
            brand = name
        else:
            continue  # a wordmark
        if UNWANTED.search(icon["body"]):
            continue
        # Some logos use the older xlink:href, which needs its namespace.
        xlink = ' xmlns:xlink="http://www.w3.org/1999/xlink"' if "xlink:" in icon["body"] else ""
        chosen[brand] = (f'<svg xmlns="http://www.w3.org/2000/svg"{xlink} viewBox="0 0 {w} {h}">'
                         f'{icon["body"]}</svg>')
    return chosen


def main() -> None:
    colour_pkg, simple_pkg = Path(sys.argv[1]), Path(sys.argv[2])
    colour = colour_logos(colour_pkg)
    simple = json.loads((simple_pkg / "data" / "simple-icons.json").read_text())
    simple_version = json.loads((simple_pkg / "package.json").read_text())["version"]
    lines = {name: f"{name}\tlight\t{svg}" for name, svg in colour.items()}
    credits = []
    for icon in simple:
        slug = icon["slug"]
        licence = (icon.get("license") or {}).get("type")
        if slug in lines or licence not in SIMPLE_OK:
            continue
        svg = (simple_pkg / "icons" / f"{slug}.svg").read_text()
        d = re.search(r' d="([^"]+)"', svg).group(1)
        # An app-icon square: the brand's colour behind, the mark at 60%
        # in whichever of white or near-black reads on it.
        mark = "111111" if luminance(icon["hex"]) > 0.45 else "ffffff"
        lines[slug] = (f'{slug}\tlight\t<svg xmlns="http://www.w3.org/2000/svg" '
                       f'viewBox="0 0 24 24"><rect width="24" height="24" fill="#{icon["hex"]}"/>'
                       f'<path transform="translate(4.8 4.8) scale(0.6)" fill="#{mark}" d="{d}"/></svg>')
        if licence in CREDIT:
            credits.append(f"- {icon['title']}: {licence}, {icon.get('source', '')}")
    here = Path(__file__).parent
    raw = ("\n".join(lines[k] for k in sorted(lines)) + "\n").encode()
    (here / "site-logos.deflate").write_bytes(zlib.compress(raw, 9)[2:-4])
    (here / "SITE-LOGOS-NOTICE.md").write_text(
        "# Site logos\n\n"
        "The logos shown next to items come from two free sets, built into the "
        "app (data/build-site-logos.py):\n\n"
        "- gilbarbara/logos (https://github.com/gilbarbara/logos), via Iconify's "
        "@iconify-json/logos, released under CC0 1.0: the full-colour logos.\n"
        f"- Simple Icons {simple_version} (https://simpleicons.org), released "
        "under CC0 1.0: one-colour logos for the other brands, drawn on a "
        "square of the brand's colour.\n\n"
        "The logos are trademarks of their owners and are shown only to "
        "recognise a saved site; BlackBoxus isn't connected with or endorsed "
        "by them.\n\n"
        "These Simple Icons logos have their own licences, which ask for credit:\n\n"
        + "\n".join(sorted(credits)) + "\n")
    print(f"{len(colour)} colour + {len(lines) - len(colour)} one-colour logos, "
          f"{len(raw)} bytes, {(here / 'site-logos.deflate').stat().st_size} compressed")


if __name__ == "__main__":
    main()
