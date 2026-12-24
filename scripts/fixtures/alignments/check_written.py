#!/usr/bin/env python3
"""Loads CloneBio's own alignment files (tests/fixtures/alignments/written-by-clonebio.*) with Biopython and compares them with the
opuntia rows they were made from. Run: python3 -I check_written.py <biopython-site-dir>"""
import os, sys
sys.path.insert(0, sys.argv[1])
from Bio import AlignIO
here = os.path.dirname(os.path.abspath(__file__))
fx = os.path.join(here, '..', '..', '..', 'crates', 'clonebio-core', 'tests', 'fixtures', 'alignments')
src = AlignIO.read(os.path.join(fx, 'opuntia.aln'), 'clustal')
want = [str(r.seq).upper()[:130] for r in src[:3]]
bad = 0
for ext, fmt in [('aln', 'clustal'), ('sto', 'stockholm'), ('phy', 'phylip'), ('phyr', 'phylip-relaxed')]:
    a = AlignIO.read(os.path.join(fx, 'written-by-clonebio.' + ext), fmt)
    got = [str(r.seq).upper() for r in a]
    ok = got == want
    bad += not ok
    print(f'{ext:5} {fmt:15} {len(a)} sequences x {a.get_alignment_length()}  {"same rows" if ok else "DIFFERENT"}')
sys.exit(1 if bad else 0)
