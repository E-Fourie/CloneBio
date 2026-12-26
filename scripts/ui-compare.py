#!/usr/bin/env python3
"""Side-by-side of two screenshots (reference left, native right) plus a difference strip, for checking the native UI against the real app.

    python3 scripts/ui-compare.py reference.png native.png out.png [--crop X,Y,W,H]

Both images are scaled to the same width first. Needs Pillow."""
import sys
from PIL import Image, ImageChops

args = [a for a in sys.argv[1:] if not a.startswith("--")]
crop = None
for a in sys.argv[1:]:
    if a.startswith("--crop"):
        crop = [int(v) for v in sys.argv[sys.argv.index(a) + 1].split(",")]
        args = [x for x in args if x != sys.argv[sys.argv.index(a) + 1]]
ref, nat, out = args[:3]
a, b = Image.open(ref).convert("RGB"), Image.open(nat).convert("RGB")
b = b.resize(a.size) if b.size != a.size else b
if crop:
    x, y, w, h = crop
    a, b = a.crop((x, y, x + w, y + h)), b.crop((x, y, x + w, y + h))
diff = ImageChops.difference(a, b).point(lambda v: min(255, v * 4))
sheet = Image.new("RGB", (a.width * 3 + 20, a.height), (255, 0, 255))
sheet.paste(a, (0, 0)); sheet.paste(b, (a.width + 10, 0)); sheet.paste(diff, (a.width * 2 + 20, 0))
sheet.save(out)
print("wrote", out, sheet.size)
