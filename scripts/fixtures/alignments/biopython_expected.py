#!/usr/bin/env python3
"""Writes tests/fixtures/alignments/biopython-expected.json: what Biopython reads from each alignment sample (names and gapped rows).
Biopython is the independent oracle for crates/clonebio-core/tests/alignments.rs. Run: python3 -I biopython_expected.py <biopython-site-dir>
(Biopython 1.89 was used; install it into a scratch directory, not into the project: pip install --target DIR biopython)."""
import json, os, sys
sys.path.insert(0, sys.argv[1])
from Bio import AlignIO
here = os.path.dirname(os.path.abspath(__file__))
fx = os.path.join(here, '..', '..', '..', 'crates', 'clonebio-core', 'tests', 'fixtures', 'alignments')
files = {'opuntia.aln': 'clustal', 'clustalw.aln': 'clustal', 'hedgehog.aln': 'clustal', 'simple.sth': 'stockholm', 'pfam2.seed.txt': 'stockholm',
         'interlaced.phy': 'phylip', 'sequential.phy': 'phylip-sequential', 'hennigian.phy': 'phylip', 'horses.phy': 'phylip', 'reference_dna.phy': 'phylip'}
out = {}
for name, fmt in files.items():
    try:
        a = next(AlignIO.parse(os.path.join(fx, name), fmt))   # the first alignment of the file
    except ValueError as e:
        print('Biopython cannot read', name, 'as', fmt, ':', e)   # such a file is left out: there is no oracle answer for it
        continue
    out[name] = {'format': fmt, 'names': [r.id for r in a], 'rows': [str(r.seq).upper().replace('.', '-') for r in a]}
json.dump(out, open(os.path.join(fx, 'biopython-expected.json'), 'w'), indent=1)
print('wrote', len(out), 'alignments; Biopython', __import__('Bio').__version__)
