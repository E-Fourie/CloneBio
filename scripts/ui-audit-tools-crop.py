#!/usr/bin/env python3
"""usage: ui-audit-tools-crop.py <audit/tools dir> <real name> <native name> [theme]: real (left) and native (right) pane area side by side"""
import sys
from PIL import Image
d, r, n = sys.argv[1:4]; t = sys.argv[4] if len(sys.argv) > 4 else 'light'
a = Image.open(f'{d}/real/{r}-{t}.png').crop((268, 0, 1280, 850)); b = Image.open(f'{d}/native/{n}-{t}.png').crop((268, 0, 1280, 850))
s = Image.new('RGB', (2034, 850), (255, 0, 255)); s.paste(a, (0, 0)); s.paste(b, (1022, 0)); s.save(f'{d}/cmp/pane-{r}-{t}.png')
