// Regression tests for the readers and editors. Convention: test/regress/README.md.
const test = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const path = require('node:path');
const fmt = require('../../app/js/core/formats.js');
const dig = require('../../app/js/core/digest.js');
const clip = require('../../app/js/core/clip.js');

const read = f => fs.readFileSync(path.join(__dirname, f));
const doc = f => fmt.parse(path.basename(f), new Uint8Array(read(f))).docs[0];

test('regress 4a14b39: an EcoRI site over the origin of a ring gives the AATT overhang', () => {
  const r = dig.digest(doc('formats/4a14b39-origin-overhang.gb'), ['EcoRI']);
  const ends = r.fragments.flatMap(f => [f.leftEnd, f.rightEnd]).filter(Boolean);
  assert.ok(ends.length);
  for (const e of ends) assert.strictEqual(e.bases, 'AATT');
});

test('regress 4a14b39: copying a minus-strand join keeps its parts in reading order', () => {
  const d = doc('formats/4a14b39-minus-strand-join.gb');
  assert.deepStrictEqual(d.features[0].locations.map(l => l.from), [20, 0]);
  const piece = clip.extract(d, { from: 0, to: 40 });
  assert.deepStrictEqual(piece.features[0].locations.map(l => l.from), [20, 0]);
});

test('regress f48e178: a short protein made of ambiguity-code letters is a protein, and real DNA with ambiguity codes stays DNA', () => {
  assert.strictEqual(doc('formats/f48e178-short-protein.fa').molecule, 'protein');
  assert.strictEqual(doc('formats/f48e178-ambiguous-dna.fa').molecule, 'DNA');
});
