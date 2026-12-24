# Loads CloneBio's SBOL 2 output with pySBOL2 1.4, validates it and prints what pySBOL2 sees.
# Run: pip install --target sb sbol2; python3 -I sbol2_check.py written-by-clonebio.xml
import sys
sys.path.insert(0, 'sb')
import sbol2
d = sbol2.Document()
d.read(sys.argv[1])
rep = d.validate()
print('validation:', rep)
for c in d.componentDefinitions:
    s = d.getSequence(c.sequences[0])
    print(c.displayId, c.name, len(s.elements), list(c.types), [(a.name, [(l.start, l.end, l.orientation) for l in a.locations]) for a in c.sequenceAnnotations])
