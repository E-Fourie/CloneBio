const test = require('node:test');
const assert = require('node:assert');
const dna = require('../app/js/core/dna.js');
const clip = require('../app/js/core/clip.js');
const edit = require('../app/js/core/edit.js');
const fmt = require('../app/js/core/formats.js');

const SEQ = 'ACGTACGTTGCAAGGCTTACCGGATCCAATTGGCATGCAAA';   // 41 bases
const feat = (name, from, to, strand) => ({ type: 'CDS', name, strand, locations: [{ from, to, strand }], qualifiers: { label: [name] } });
const d = fmt.makeDoc({ name: 'src', seq: SEQ, circular: true, features: [feat('inside', 10, 20, 1), feat('edge', 0, 14, -1), feat('away', 30, 38, 1)] });

test('a copy is plain DNA, with the annotations inside it positioned from its start', () => {
  const c = clip.extract(d, { from: 8, to: 30 });
  assert.strictEqual(c.text, SEQ.slice(8, 30));
  assert.deepStrictEqual(c.features.map(f => [f.name, f.locations[0].from, f.locations[0].to, f.strand]), [['inside', 2, 12, 1], ['edge', 0, 6, -1]]);
  assert.match(c.features.find(f => f.name === 'edge').qualifiers.note[0], /partial/);
  assert.strictEqual(c.features.find(f => f.name === 'inside').qualifiers.note, undefined);
});

test('a reverse complement copy reads the reverse complement and turns the annotations round', () => {
  const c = clip.extract(d, { from: 8, to: 30 }, { reverse: true });
  assert.strictEqual(c.text, dna.reverseComplement(SEQ.slice(8, 30)));
  const inside = c.features.find(f => f.name === 'inside');
  assert.strictEqual(inside.strand, -1);
  assert.strictEqual(c.text.slice(inside.locations[0].from, inside.locations[0].to), dna.reverseComplement(SEQ.slice(10, 20)));
});

test('pasting a copy into another sequence brings its annotations, in the right place', () => {
  const target = fmt.makeDoc({ name: 'dst', seq: 'TTTTTTTTTTTTTTTTTTTT', circular: false });
  const c = clip.extract(d, { from: 8, to: 30 });
  const pasted = edit.replaceRange(target, 5, 5, c.text);
  const withFeatures = Object.assign({}, pasted, { features: clip.place(c.features, 5).map((f, i) => Object.assign(f, { id: i + 1 })) });
  const inside = withFeatures.features.find(f => f.name === 'inside');
  assert.strictEqual(dna.sliceRange(withFeatures.seq, inside.locations[0]), SEQ.slice(10, 20));
});

test('a copy over the origin, and nothing copied when nothing is selected inside', () => {
  const c = clip.extract(d, { from: 36, to: 5 });
  assert.strictEqual(c.text, SEQ.slice(36) + SEQ.slice(0, 5));
  assert.deepStrictEqual(c.features.map(f => f.name), ['away', 'edge']);
  assert.strictEqual(clip.extract(d, { from: 39, to: 41 }).features.length, 0);
});
