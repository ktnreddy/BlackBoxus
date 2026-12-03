#!/usr/bin/env python3
"""Builds site-logos.deflate, the brand logos shown next to items.

The logos come from Simple Icons (https://simpleicons.org, CC0), from its
npm package, unpacked here:

    npm pack simple-icons@16.39.0 && tar xzf simple-icons-16.39.0.tgz
    pip install svgelements
    python3 build-site-logos.py package

Each logo is one path on a 24x24 grid, filled. Its outline is rewritten
with only M, L, C and Z, in absolute coordinates, so every app can draw it
with a few lines of code. Only logos whose licence lets us ship them are
kept: none given (a brand's own mark), or a permissive licence. Logos with
share-alike, non-commercial or no-derivatives terms are left out.

The output is deflate-compressed text, one logo per line:

    slug <tab> brand colour (hex) <tab> outline

and SITE-LOGOS-NOTICE.md lists the source and the logos that ask for credit.
"""

import json
import re
import sys
import zlib
from pathlib import Path

from svgelements import Arc, Close, CubicBezier, Line, Move, Path as SvgPath, QuadraticBezier

OK_LICENCES = {None, "CC0-1.0", "MIT", "Apache-2.0", "BSD-3-Clause", "Unlicense",
               "CC-BY-4.0", "CC-BY-3.0", "CC-BY-2.5"}
CREDIT = {"MIT", "Apache-2.0", "BSD-3-Clause", "CC-BY-4.0", "CC-BY-3.0", "CC-BY-2.5"}


def num(v: float) -> str:
    s = f"{v:.1f}".rstrip("0").rstrip(".")
    return "0" if s in ("-0", "") else s


def outline(d: str) -> str:
    out = []
    for seg in SvgPath(d):
        if isinstance(seg, Move):
            out.append(f"M{num(seg.end.x)} {num(seg.end.y)}")
        elif isinstance(seg, Close):
            out.append("Z")
        elif isinstance(seg, Line):
            out.append(f"L{num(seg.end.x)} {num(seg.end.y)}")
        elif isinstance(seg, (CubicBezier, QuadraticBezier, Arc)):
            curves = [seg] if isinstance(seg, CubicBezier) else (
                list(seg.as_cubic_curves()) if isinstance(seg, Arc) else [CubicBezier(
                    seg.start,
                    seg.start + (seg.control - seg.start) * (2 / 3),
                    seg.end + (seg.control - seg.end) * (2 / 3),
                    seg.end)])
            for c in curves:
                out.append("C" + " ".join(num(v) for v in (
                    c.control1.x, c.control1.y, c.control2.x, c.control2.y, c.end.x, c.end.y)))
        else:
            raise ValueError(f"unexpected segment {type(seg).__name__}")
    return "".join(out)


def main() -> None:
    pkg = Path(sys.argv[1])
    data = json.loads((pkg / "data" / "simple-icons.json").read_text())
    version = json.loads((pkg / "package.json").read_text())["version"]
    lines, credits = [], []
    for icon in sorted(data, key=lambda i: i["slug"]):
        licence = (icon.get("license") or {}).get("type")
        if licence not in OK_LICENCES:
            continue
        svg = (pkg / "icons" / f"{icon['slug']}.svg").read_text()
        d = re.search(r' d="([^"]+)"', svg).group(1)
        lines.append(f"{icon['slug']}\t{icon['hex']}\t{outline(d)}")
        if licence in CREDIT:
            credits.append(f"- {icon['title']}: {licence}, {icon.get('source', '')}")
    here = Path(__file__).parent
    raw = ("\n".join(lines) + "\n").encode()
    (here / "site-logos.deflate").write_bytes(zlib.compress(raw, 9)[2:-4])
    (here / "SITE-LOGOS-NOTICE.md").write_text(
        "# Site logos\n\n"
        f"The logos shown next to items come from Simple Icons {version} "
        "(https://simpleicons.org), released under CC0 1.0. The logos are "
        "trademarks of their owners and are shown only to recognise a "
        "saved site; BlackBoxus isn't connected with or endorsed by them.\n\n"
        "These logos have their own licences, which ask for credit:\n\n"
        + "\n".join(credits) + "\n")
    print(f"{len(lines)} logos, {len(raw)} bytes, "
          f"{(here / 'site-logos.deflate').stat().st_size} compressed")


if __name__ == "__main__":
    main()
