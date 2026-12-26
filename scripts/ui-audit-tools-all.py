#!/usr/bin/env python3
"""usage: ui-audit-tools-all.py <audit/tools dir>: native capture of every state that has a real capture (light and dark), then a real|native|diff sheet of each.
Needs target/debug/clonebio-app built with --features screenshots."""
import os, re, subprocess, sys
from PIL import Image, ImageChops
d = sys.argv[1]
os.makedirs(f'{d}/native', exist_ok=True); os.makedirs(f'{d}/cmp', exist_ok=True)
skip = re.compile(r'^$^')
for f in sorted(os.listdir(f'{d}/real')):
    m = re.match(r'(.*)-(light|dark)\.png$', f)
    if not m: continue
    name, theme = m.groups()
    scene = name if name.startswith('cloning') else 'wb-' + name
    out = f'{d}/native/{scene}-{theme}.png'
    cmd = ['target/debug/clonebio-app', '--screenshot', out, '--view', scene, '--size', '1280x850', '--scale', '1'] + (['--dark'] if theme == 'dark' else [])
    subprocess.run(cmd, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    if not os.path.exists(out): print('no native', scene); continue
    a, b = Image.open(f'{d}/real/{f}').convert('RGB'), Image.open(out).convert('RGB')
    if a.width > 1300: a = a.resize((1280, 850), Image.LANCZOS)   # captured on a 2x display
    if b.size != a.size: b = b.resize(a.size)
    a, b = a.crop((268, 0, 1280, 850)), b.crop((268, 0, 1280, 850))
    diff = ImageChops.difference(a, b).point(lambda v: min(255, v * 4))
    s = Image.new('RGB', (a.width * 3 + 20, a.height), (255, 0, 255)); s.paste(a, (0, 0)); s.paste(b, (a.width + 10, 0)); s.paste(diff, (a.width * 2 + 20, 0))
    s.save(f'{d}/cmp/{name}-{theme}.png')
    print(name, theme, 'mean diff', round(sum(ImageChops.difference(a, b).convert('L').getdata()) / (a.width * a.height), 2))
