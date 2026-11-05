// Regression tests for bugs found in a code sweep.
const test = require('node:test');
const assert = require('node:assert');
const C = '../app/js/core/';
const F = require(C + 'formats.js'), D = require(C + 'digest.js'), E = require(C + 'edit.js'), clip = require(C + 'clip.js');
const A = require(C + 'assembly.js'), FD = require(C + 'featuredetect.js'), PL = require(C + 'primerlist.js');

test('an EcoRI site over the origin of a ring gives the AATT overhang', () => {
  const doc = F.makeDoc({ name: 'o', seq: 'ATTC' + 'C'.repeat(30) + 'GA', circular: true });
  const r = D.digest(doc, ['EcoRI']);
  const ends = r.fragments.flatMap(f => [f.leftEnd, f.rightEnd]).filter(Boolean);
  assert.ok(ends.length);
  for (const e of ends) assert.strictEqual(e.bases, 'AATT');
});

test('inserting at the origin keeps a wrapped feature as one part that holds the new bases', () => {
  const doc = F.makeDoc({ name: 'e', seq: 'A'.repeat(100), circular: true, features: [{ type: 'CDS', name: 'w', strand: 1, locations: [{ from: 90, to: 10, strand: 1 }], qualifiers: {} }] });
  const at0 = E.replaceRange(doc, 0, 0, 'GG');
  assert.deepStrictEqual(at0.features[0].locations.map(l => [l.from, l.to]), [[92, 12]]);
  const atEnd = E.replaceRange(doc, 100, 100, 'GG');
  assert.deepStrictEqual(atEnd.features[0].locations.map(l => [l.from, l.to]), [[90, 10]]);
});

test('copying a minus strand join keeps its parts in reading order', () => {
  const doc = F.makeDoc({ name: 'm', seq: 'ACGT'.repeat(15), features: [{ type: 'CDS', name: 'm', strand: -1, locations: [{ from: 20, to: 30, strand: -1 }, { from: 0, to: 10, strand: -1 }], qualifiers: {} }] });
  const piece = clip.extract(doc, { from: 0, to: 40 });
  assert.deepStrictEqual(piece.features[0].locations.map(l => l.from), [20, 0]);
});

test('library parts that read the same on both strands are found at every position', () => {
  const pal = 'GCATGCATGCATGCATGC';
  const filler = n => Array.from({ length: n }, (_, i) => 'TTAGGCCAAT'[(i * 7) % 10]).join('');
  const seq = filler(50) + pal + filler(60) + pal + filler(40);
  const hits = FD.detect({ seq, circular: false, features: [] }, [{ name: 'pal', type: 'misc_feature', seq: pal }]);
  assert.strictEqual(hits.filter(h => h.name === 'pal').length, 2);
});

test('a short protein made only of letters that are also ambiguity codes is still a protein', () => {
  const docs = F.parseFasta ? F.parseFasta('>p\nMKV\n') : F.parse('p.fa', '>p\nMKV\n');
  assert.strictEqual((Array.isArray(docs) ? docs : docs.docs)[0].molecule, 'protein');
  const dnaDocs = F.parseFasta ? F.parseFasta('>d\nACGTNACGTRACGT\n') : F.parse('d.fa', '>d\nACGTNACGTRACGT\n');
  assert.strictEqual((Array.isArray(dnaDocs) ? dnaDocs : dnaDocs.docs)[0].molecule, 'DNA');
});

test('one piece does not assemble into an empty ring', () => {
  const CL = require(C + 'cloning.js');
  const piece = A.bluntFragment(F.makeDoc({ name: 'x', seq: 'ACGTTGCAAGCTTGGATCCAATTC'.repeat(3) }), 0, 72);
  assert.deepStrictEqual(CL.overlapAssemble([piece], { minOverlap: 15 }), []);
});

test('Golden Gate takes only Type IIS enzymes', () => {
  const enz = require(C + 'enzymes.js'), CL = require(C + 'cloning.js'), L = require(C + 'enzymelists.js');
  for (const n of L.GG) if (enz.byName[n]) assert.ok(enz.isTypeIIS(enz.byName[n]), n + ' should be Type IIS');
  assert.ok(!enz.isTypeIIS(enz.byName.EcoRI));
  const doc = F.makeDoc({ name: 'v', seq: 'ACGT'.repeat(30), circular: true });
  const r = CL.goldenGate({ enzyme: 'EcoRI', parts: [{ doc }, { doc }] });
  assert.ok(r.errors.some(m => /Type IIS/.test(m)));
  assert.throws(() => CL.goldenGatePart({ enzyme: 'EcoRI', cds: 'ATG', left: 'AATT', right: 'GCTT' }), /Type IIS/);
});
