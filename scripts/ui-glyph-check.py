#!/usr/bin/env python3
# Run from crates/clonebio-app: lists every non-ASCII character in the Rust sources that Inter (400/600/700) lacks.
import sys,glob,collections,unicodedata
from fontTools.ttLib import TTFont
cm={}
for n in ['Inter-400','Inter-600','Inter-700','Hack-Regular','CloneBio-Fallback']:
    cm[n]=set(TTFont(f'assets/fonts/{n}.ttf').getBestCmap().keys())
inter=(cm['Inter-400']&cm['Inter-600']&cm['Inter-700'])|cm['CloneBio-Fallback']|cm['Hack-Regular']
files=[f for f in glob.glob('src/**/*.rs',recursive=True)]+glob.glob('../clonebio-core/src/**/*.rs',recursive=True)
bad=collections.defaultdict(list)
for f in files:
    for i,l in enumerate(open(f,encoding='utf8'),1):
        s=l.strip()
        if s.startswith('//'): continue
        for ch in l:
            if ord(ch)>127 and ord(ch) not in inter:
                bad[ch].append(f"{f}:{i}")
for ch,v in sorted(bad.items()):
    print(f"U+{ord(ch):04X} {ch} {unicodedata.name(ch,'?')} hack={'Y' if ord(ch) in cm['Hack-Regular'] else 'n'} x{len(v)} e.g. {v[0]} {v[1] if len(v)>1 else ''}")
