# Makes the SBOL 3 test file with pySBOL3 1.2 (Apache-2.0, https://github.com/SynBioDex/pySBOL3) and writes what pySBOL3 reads from it as JSON.
# Run: pip install --target sb sbol3; python3 -I sbol3_make.py <outdir>
import sys, json
sys.path.insert(0, 'sb')
import sbol3
out = sys.argv[1]
sbol3.set_namespace('https://example.org/clonebio')
doc = sbol3.Document()
s1 = sbol3.Sequence('pdemo_seq', elements='ACGTACGTAAGGCCTTAACCGGTTAAAACCCCGGGGTTTTACGTACGTAA', encoding=sbol3.IUPAC_DNA_ENCODING)
c1 = sbol3.Component('pdemo', sbol3.SBO_DNA, name='pDemo', description='A demo plasmid')
c1.types.append(sbol3.SO_CIRCULAR)
c1.sequences = [s1]
c1.features = [
    sbol3.SequenceFeature(locations=[sbol3.Range(s1, 5, 20, orientation=sbol3.SBOL_INLINE)], roles=[sbol3.SO_PROMOTER], name='pTest'),
    sbol3.SequenceFeature(locations=[sbol3.Range(s1, 25, 40, orientation=sbol3.SBOL_REVERSE_COMPLEMENT)], roles=[sbol3.SO_CDS], name='cdsRev'),
    sbol3.SequenceFeature(locations=[sbol3.Range(s1, 1, 3), sbol3.Range(s1, 45, 50, orientation=sbol3.SBOL_INLINE)], roles=['https://identifiers.org/SO:0000139'], name='two parts'),
    sbol3.SequenceFeature(locations=[sbol3.Range(s1, 41, 44)], roles=['https://identifiers.org/SO:0009999'], name='unmapped role'),
]
s2 = sbol3.Sequence('hairpin_seq', elements='GGAUCCAUUGACGUA', encoding=sbol3.IUPAC_RNA_ENCODING)
c2 = sbol3.Component('hairpin', sbol3.SBO_RNA, name='hairpin RNA')
c2.sequences = [s2]
c2.types.append(sbol3.SO_LINEAR)
s3 = sbol3.Sequence('prot_seq', elements='MKVLAAGIVGLLLAQ', encoding=sbol3.IUPAC_PROTEIN_ENCODING)
c3 = sbol3.Component('prot', sbol3.SBO_PROTEIN, name='small protein')
c3.sequences = [s3]
c3.features = [sbol3.SequenceFeature(locations=[sbol3.Range(s3, 2, 6)], name='motif')]
for o in (s1, c1, s2, c2, s3, c3): doc.add(o)
assert not list(doc.validate()), list(doc.validate())
doc.write(out + '/pysbol3-demo.xml', sbol3.RDF_XML)
exp = {}
for c in [o for o in doc.objects if isinstance(o, sbol3.Component)]:
    seq = doc.find(c.sequences[0])
    exp[c.display_id] = {'name': c.name, 'description': c.description, 'elements': seq.elements,
        'types': sorted(c.types), 'features': [{'name': f.name, 'roles': list(f.roles), 'ranges': [[l.start, l.end, l.orientation or ''] for l in f.locations]} for f in c.features]}
json.dump(exp, open(out + '/pysbol3-demo.json', 'w'), indent=1, sort_keys=True)
