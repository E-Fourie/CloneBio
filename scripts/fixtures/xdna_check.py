#!/usr/bin/env python3
"""Loads the .xdna file CloneBio wrote (crates/clonebio-core/tests/fixtures/xdna/written-by-clonebio.xdna, from test/golden/seq/small-circular.gb)
with Biopython's xdna reader and compares sequence, topology and features with the GenBank file. Run: python3 -I xdna_check.py <biopython-site-dir>"""
import os, sys
sys.path.insert(0, sys.argv[1])
from Bio import SeqIO
root = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', '..')
gb = SeqIO.read(os.path.join(root, 'test', 'golden', 'seq', 'small-circular.gb'), 'genbank')
x = SeqIO.read(os.path.join(root, 'crates', 'clonebio-core', 'tests', 'fixtures', 'xdna', 'written-by-clonebio.xdna'), 'xdna')
ok = str(x.seq).upper() == str(gb.seq).upper() and x.annotations.get('topology') == gb.annotations.get('topology')
print('sequence + topology', 'same' if ok else 'DIFFERENT', x.annotations.get('topology'))
want = sorted((f.type, int(f.location.start), int(f.location.end), f.location.strand) for f in gb.features if f.type != 'source')
got = sorted((f.type, int(f.location.start), int(f.location.end), f.location.strand) for f in x.features)
print('features', len(got), 'same' if got == want else f'DIFFERENT\n  want {want}\n  got  {got}')
sys.exit(0 if ok and got == want else 1)
