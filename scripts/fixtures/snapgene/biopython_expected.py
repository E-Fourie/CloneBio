# Writes biopython-expected.json: what Biopython reads from the SnapGene and xdna fixtures.
# Run: pip install --target bp biopython; python3 biopython_expected.py <fixtures dir with the files> > biopython-expected.json
import sys, json
sys.path.insert(0, 'bp')
from Bio import SeqIO
d = sys.argv[1]
out = {}
for f in ['sample-d.dna', 'sample-e.dna', 'sample-f.dna', 'pFA-KanMX4.dna', 'looped_feature.dna']:
    r = SeqIO.read(f'{d}/{f}', 'snapgene')
    out[f] = {'seq': str(r.seq), 'topology': r.annotations.get('topology'),
              'features': [{'type': x.type, 'start': int(x.location.start), 'end': int(x.location.end), 'strand': x.location.strand, 'label': x.qualifiers.get('label', [''])[0]} for x in r.features]}
for f in ['sample-a.xdna', 'sample-b.xdna', 'sample-c.xprt']:
    r = SeqIO.read(f'{d}/{f}', 'xdna')
    out[f] = {'seq': str(r.seq), 'molecule_type': r.annotations.get('molecule_type'), 'topology': r.annotations.get('topology'), 'description': r.description,
              'features': [{'type': x.type, 'start': int(x.location.start), 'end': int(x.location.end), 'strand': x.location.strand, 'q': {k: v for k, v in x.qualifiers.items()}} for x in r.features]}
print(json.dumps(out))
