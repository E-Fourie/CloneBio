#!/usr/bin/env python3
"""Make build/icon.ico and build/doc.ico (16, 32, 48 and 256 px, PNG inside) from build/icon.svg and build/doc.svg.

macOS only for the rasterising (it uses `sips`, as scripts/package-native.sh does); the .ico files are committed, so Windows
packaging and CI need no rasteriser. Run on a Mac after changing an SVG:  python3 scripts/make_ico.py
"""
import os, struct, subprocess, sys, tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SIZES = (16, 32, 48, 256)


def make(svg, out):
    pngs = []
    with tempfile.TemporaryDirectory() as t:
        for s in SIZES:
            p = os.path.join(t, "%d.png" % s)
            subprocess.run(["sips", "-s", "format", "png", "-z", str(s), str(s), svg, "--out", p], check=True, capture_output=True)
            with open(p, "rb") as f:
                pngs.append((s, f.read()))
    head = struct.pack("<HHH", 0, 1, len(pngs))
    off = 6 + 16 * len(pngs)
    entries, data = b"", b""
    for s, d in pngs:
        entries += struct.pack("<BBBBHHII", s % 256, s % 256, 0, 0, 1, 32, len(d), off + len(data))
        data += d
    with open(out, "wb") as f:
        f.write(head + entries + data)
    print(out, os.path.getsize(out), "bytes")


if __name__ == "__main__":
    for n in ("icon", "doc"):
        make(os.path.join(ROOT, "build", n + ".svg"), os.path.join(ROOT, "build", n + ".ico"))
