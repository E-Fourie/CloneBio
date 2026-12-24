# Makes crates/clonebio-core/tests/fixtures/sbol2/pysbol2-demo.xml with pySBOL2 (the oracle), after pySBOL2's own validate(), and
# pysbol2-demo.json: what pySBOL2 reads back from the file. The content is made up (no third-party data).
# Run: pip install --target sb sbol2; python3 -I sbol2_make.py <output-dir>
import json, sys
sys.path.insert(0, 'sb')
import sbol2
out = sys.argv[1]
sbol2.Config.setOption('sbol_typed_uris', False)
sbol2.setHomespace('https://example.org/clonebio-test')
doc = sbol2.Document()
SO = 'http://identifiers.org/so/'
dna = 'ATGAAACGCATTAGCACCACCATTACCACCACCATCACCATTACCACAGGTAACGGTGCGGGCTGAGGATCCGAATTCAAAAAAAGCTTGGCAGCCAATTCACGGGGAC'
cd = sbol2.ComponentDefinition('pDemo', sbol2.BIOPAX_DNA); cd.name = 'pDemo'; cd.description = 'A made-up demo plasmid'
cd.addType(sbol2.SO_CIRCULAR); cd.roles = [sbol2.SO_PLASMID]
s = sbol2.Sequence('pDemo_seq', dna, sbol2.SBOL_ENCODING_IUPAC); doc.addSequence(s); cd.sequences = [s]
def ann(cd, id, name, role, ranges):
    a = cd.sequenceAnnotations.create(id); a.name = name
    if role: a.roles = [role]
    for i, (st, en, o) in enumerate(ranges):
        a.locations.createRange(f'{id}_r{i+1}'); r = a.locations[i]; r.start = st; r.end = en
        if o: r.orientation = o
ann(cd, 'cds1', 'demoCDS', SO + 'SO:0000316', [(1, 60, sbol2.SBOL_ORIENTATION_INLINE)])
ann(cd, 'prom1', 'demoPromoter', SO + 'SO:0000167', [(61, 80, sbol2.SBOL_ORIENTATION_REVERSE_COMPLEMENT)])
ann(cd, 'two1', 'two parts', SO + 'SO:0000139', [(81, 90, sbol2.SBOL_ORIENTATION_INLINE), (95, 100, sbol2.SBOL_ORIENTATION_INLINE)])
ann(cd, 'odd1', 'unmapped role', 'http://identifiers.org/so/SO:0000704', [(101, 109, None)])
doc.addComponentDefinition(cd)
rna = sbol2.ComponentDefinition('rDemo', sbol2.BIOPAX_RNA); rna.name = 'rDemo'
rs = sbol2.Sequence('rDemo_seq', 'GGAUCCAUUGACGUAAGCUU', sbol2.SBOL_ENCODING_IUPAC); doc.addSequence(rs); rna.sequences = [rs]; doc.addComponentDefinition(rna)
pr = sbol2.ComponentDefinition('pep1', sbol2.BIOPAX_PROTEIN); pr.name = 'pep1'; pr.description = 'a peptide'
ps = sbol2.Sequence('pep1_seq', 'MKRISTTITTTITITTGNGAG', sbol2.SBOL_ENCODING_IUPAC_PROTEIN); doc.addSequence(ps); pr.sequences = [ps]; doc.addComponentDefinition(pr)
rep = doc.validate()
assert str(rep) == 'Valid.', rep
doc.write(out + '/pysbol2-demo.xml')
d2 = sbol2.Document(); d2.read(out + '/pysbol2-demo.xml')
res = {}
for c in d2.componentDefinitions:
    sq = d2.getSequence(c.sequences[0])
    res[c.displayId] = {'name': c.name, 'description': c.description, 'types': list(c.types), 'roles': list(c.roles), 'elements': sq.elements, 'encoding': sq.encoding,
        'annotations': [{'name': a.name, 'roles': list(a.roles), 'ranges': [(l.start, l.end, l.orientation) for l in a.locations]} for a in c.sequenceAnnotations]}
json.dump(res, open(out + '/pysbol2-demo.json', 'w'), indent=1, default=str)
print('wrote', len(res), 'definitions')
