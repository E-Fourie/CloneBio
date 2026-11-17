// Wave 2 slice A, S15: compare two sequences with a feature-aware diff (built on core/docdiff.js).
// Each example is small enough to check by hand: identity is the bases common in order over the longer length.
const test = require('node:test');
const assert = require('node:assert');
const C = require('../app/js/core/compare.js');

const feat = (id, name, from, to, strand) => ({ id, type: 'misc_feature', name, strand: strand || 1, locations: [{ from, to, strand: strand || 1 }], qualifiers: {}, color: null });
const doc = (seq, features) => ({ name: 'd', molecule: 'DNA', seq, circular: false, features: features || [], primers: [], meta: {} });

test('identical sequences: identity 1, one unchanged segment, no feature differences', () => {
  const a = doc('ACGTACGTAC', [feat(1, 'G', 4, 8)]);
  const r = C.compare(a, doc('ACGTACGTAC', [feat(1, 'G', 4, 8)]));
  assert.strictEqual(r.identity, 1); assert.deepStrictEqual(r.segments, [{ kind: 'same', aFrom: 0, aTo: 10, bFrom: 0, bTo: 10 }]);
  assert.strictEqual(r.features.length, 0); assert.strictEqual(r.diff.same, true);
});

test('one substitution: identity is 9/10, the rows show a single "." and the segments are same, change, same', () => {
  const r = C.compare(doc('ACGTACGTAC'), doc('ACGTTCGTAC'));
  assert.ok(Math.abs(r.identity - 0.9) < 1e-12);
  assert.deepStrictEqual(r.segments.map(s => s.kind), ['same', 'change', 'same']);
  assert.deepStrictEqual([r.segments[1].a, r.segments[1].b, r.segments[1].aFrom, r.segments[1].bFrom], ['A', 'T', 4, 4]);
  assert.strictEqual(r.rows.marks, '||||.|||||'); assert.strictEqual(r.rows.a, 'ACGTACGTAC'); assert.strictEqual(r.rows.b, 'ACGTTCGTAC');
});

test('an insertion before a feature moves its position but not its meaning; the lines say what happened in words', () => {
  // second = first with TT put in after the first 2 bases: AC TT GTACGTAC ... the feature at 4..8 follows the bases to 6..10
  const a = doc('ACGTACGTAC', [feat(1, 'G', 4, 8)]);
  const b = doc('ACTTGTACGTAC', [feat(1, 'G', 6, 10)]);
  const r = C.compare(a, b);
  assert.strictEqual(r.lengthB, 12); assert.strictEqual(r.common, 10);
  assert.ok(Math.abs(r.identity - 10 / 12) < 1e-12);
  assert.strictEqual(r.rows.a, 'AC--GTACGTAC'); assert.strictEqual(r.rows.b, 'ACTTGTACGTAC');
  assert.strictEqual(r.features.length, 0, 'the feature only followed the bases, so it is not a difference');
  assert.strictEqual(r.diff.counts.shifted, 1);
});

test('features that were added, removed, moved or changed are listed in plain words', () => {
  const a = doc('ACGTACGTACGTACGTACGT', [feat(1, 'keep', 0, 4), feat(2, 'gone', 5, 8), feat(3, 'slide', 10, 14), feat(4, 'flip', 15, 19, 1)]);
  const b = doc('ACGTACGTACGTACGTACGT', [feat(1, 'keep', 0, 4), feat(3, 'slide', 11, 15), feat(4, 'flip', 15, 19, -1), feat(5, 'new', 8, 9)]);
  const r = C.compare(a, b);
  const kinds = r.features.map(f => f.kind).sort();
  assert.deepStrictEqual(kinds, ['added', 'changed', 'moved', 'removed']);
  const text = r.features.map(f => f.text).join('\n');
  assert.match(text, /Only in the first: gone \(misc_feature, 6\.\.8\)/);
  assert.match(text, /Only in the second: new \(misc_feature, 9\.\.9\)/);
  assert.match(text, /slide .* sits 1 base further along in the second/);
  assert.match(text, /flip .* differs/);
});

test('blocks wrap the rows and number the first base of each block; a very different pair is reported as one block (coarse)', () => {
  const r = C.compare(doc('ACGTACGTAC'), doc('ACGTTCGTAC'));
  const bl = C.blocks(r.rows, 10);
  assert.strictEqual(bl.length, 1);
  const long = C.compare(doc('A'.repeat(25) + 'C'), doc('A'.repeat(25) + 'G'));
  const wrapped = C.blocks(long.rows, 10);
  assert.deepStrictEqual(wrapped.map(x => x.at), [1, 11, 21]);
  const x = C.compare(doc('ACGT'.repeat(200)), doc('TTTTGGGGCCCC'.repeat(40)));
  assert.ok(x.segments.length >= 1); assert.ok(x.identity >= 0 && x.identity <= 1);
  assert.deepStrictEqual(C.compare(doc(''), doc('')).identity, 1);
});

test('compare keeps both documents untouched', () => {
  const a = doc('ACGT', [feat(1, 'x', 0, 2)]), b = doc('ACGA', [feat(1, 'x', 0, 2)]);
  const before = JSON.stringify([a, b]);
  C.compare(a, b);
  assert.strictEqual(JSON.stringify([a, b]), before);
});
