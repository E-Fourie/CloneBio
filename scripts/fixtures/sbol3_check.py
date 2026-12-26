# Loads CloneBio's SBOL 3 output with pySBOL3 1.2, validates it and prints what pySBOL3 sees.
# Run: pip install --target sb sbol3; python3 -I sbol3_check.py written-by-clonebio.xml
import sys
sys.path.insert(0, 'sb')
import sbol3
d = sbol3.Document()
d.read(sys.argv[1], sbol3.RDF_XML)
rep = d.validate()
print('validation problems:', len(list(rep)))
for r in rep: print(' ', r)
for c in [o for o in d.objects if isinstance(o, sbol3.Component)]:
    s = d.find(c.sequences[0])
    print(c.display_id, c.name, len(s.elements), [(f.name, [(l.start, l.end, l.orientation) for l in f.locations]) for f in c.features])
