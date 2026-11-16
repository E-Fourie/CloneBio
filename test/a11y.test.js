const test = require('node:test');
const assert = require('node:assert');
const A = require('../app/js/core/a11y.js');
const fmt = require('../app/js/core/formats.js');

const feat = (id, type, name, strand, from, to, color) => ({ id, type, name, strand, locations: [{ from, to, strand }], qualifiers: {}, color: color || '#a9d6f5' });
const doc = () => fmt.makeDoc({ name: 'd', seq: 'ACGT'.repeat(500), circular: false, features: [feat(3, 'CDS', 'zeta', 1, 400, 900), feat(1, 'gene', 'alpha', -1, 100, 300), feat(2, 'promoter', 'beta', 1, 100, 200), feat(4, 'source', 'src', 0, 0, 2000)] });

test('the colour-blind-safe palette keeps every colour apart under the three common kinds of colour-blindness', () => {
  for (const kind of ['none', 'protan', 'deutan', 'tritan']) assert.ok(A.minSeparation(A.SAFE_COLOURS, kind) > 12, kind + ' ' + A.minSeparation(A.SAFE_COLOURS, kind));
  // the usual per-type pastels do not: that is the reason for the choice
  const usual = ['#a9d6f5', '#b9e6d3', '#ffd9b8', '#ffbfc4', '#cdd3f5', '#e4f1c4'];
  assert.ok(A.minSeparation(usual, 'protan') < 6);
});

test('every type has a safe colour, and the document itself is never changed', () => {
  const d = doc(), before = JSON.stringify(d);
  const v = A.recolour(d, 'safe');
  assert.strictEqual(JSON.stringify(d), before);
  assert.notStrictEqual(v, d);
  for (const f of v.features) assert.ok(A.SAFE_COLOURS.includes(f.color), f.type);
  assert.strictEqual(A.recolour(d, 'standard'), d, 'the standard palette changes nothing');
  assert.strictEqual(A.paletteColour('standard', 'CDS'), null);
  assert.ok(A.paletteColour('safe', 'no_such_type'));
});

test('text on every safe colour has at least 4.5:1 contrast', () => {
  for (const c of A.SAFE_COLOURS) assert.ok(A.contrast(A.inkOn(c), c) >= 4.5, c);
  assert.strictEqual(A.inkOn('#ffffff'), '#1b2430');
  assert.strictEqual(A.inkOn('#000000'), '#ffffff');
  assert.strictEqual(A.inkOn('nonsense'), '#1b2430');
  assert.ok(Math.abs(A.contrast('#000000', '#ffffff') - 21) < 1e-9);
});

test('colour-blindness simulation leaves greys alone and moves reds and greens together', () => {
  assert.strictEqual(A.simulate('#808080', 'deutan'), '#808080');
  assert.ok(A.deltaE(A.simulate('#ff0000', 'protan'), A.simulate('#00aa00', 'protan')) < A.deltaE('#ff0000', '#00aa00'));
  assert.strictEqual(A.simulate('#123456', 'none'), '#123456');
});

test('the keyboard walks the annotations in reading order, round the ends, skipping the source', () => {
  const d = doc();
  assert.deepStrictEqual(A.orderFeatures(d).map(f => f.name), ['beta', 'alpha', 'zeta']);
  const id = n => d.features.find(f => f.name === n).id;
  assert.strictEqual(A.neighbour(d, id('beta'), 1).name, 'alpha');
  assert.strictEqual(A.neighbour(d, id('zeta'), 1).name, 'beta', 'wraps to the start');
  assert.strictEqual(A.neighbour(d, id('beta'), -1).name, 'zeta', 'wraps to the end');
  assert.strictEqual(A.neighbour(d, undefined, 1).name, 'beta');
  assert.strictEqual(A.neighbour(d, undefined, -1).name, 'zeta');
  assert.strictEqual(A.neighbour({ features: [] }, 1, 1), null);
});

test('list keys move by one, to the ends, and by a page, and never leave the list', () => {
  assert.strictEqual(A.moveIndex(0, 'ArrowDown', 5), 1);
  assert.strictEqual(A.moveIndex(0, 'ArrowUp', 5), 0);
  assert.strictEqual(A.moveIndex(4, 'ArrowDown', 5), 4);
  assert.strictEqual(A.moveIndex(2, 'Home', 5), 0);
  assert.strictEqual(A.moveIndex(2, 'End', 5), 4);
  assert.strictEqual(A.moveIndex(2, 'PageDown', 50, 10), 12);
  assert.strictEqual(A.moveIndex(2, 'PageUp', 50, 10), 0);
  assert.strictEqual(A.moveIndex(2, 'x', 5), 2);
  assert.strictEqual(A.moveIndex(0, 'ArrowDown', 0), -1);
});

test('an annotation is described in words, so colour is never the only way to tell what it is', () => {
  const d = doc();
  assert.strictEqual(A.describeFeature(d.features[0], 2000), 'CDS zeta, bases 401 to 900, forward strand, 500 bases');
  assert.strictEqual(A.describeFeature(d.features[1], 2000), 'gene alpha, bases 101 to 300, reverse strand, 200 bases');
  const wrap = { type: 'gene', name: 'w', strand: 0, locations: [{ from: 1900, to: 50, strand: 0 }] };
  assert.match(A.describeFeature(wrap, 2000), /bases 1,901 to 2,000 and 1 to 50, no direction, 150 bases/);
  assert.match(A.describeFeature(d.features[0], 2000, 'protein'), /residues/);
});
