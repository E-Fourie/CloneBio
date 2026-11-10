// The shared test helpers behave: the seeded generator is repeatable and the timing helper reports sane numbers.
const test = require('node:test');
const assert = require('node:assert');
const P = require('./lib/prng.js');
const dna = require('../app/js/core/dna.js');

test('the seeded generator gives the same numbers for the same seed and different numbers for another', () => {
  const a = P.mulberry32(1), b = P.mulberry32(1), c = P.mulberry32(2);
  const xs = Array.from({ length: 5 }, a), ys = Array.from({ length: 5 }, b), zs = Array.from({ length: 5 }, c);
  assert.deepStrictEqual(xs, ys);
  assert.notDeepStrictEqual(xs, zs);
  assert.ok(xs.every(x => x >= 0 && x < 1));
  // pinned so that a change to the generator (which would silently change every seeded test) is noticed
  assert.strictEqual(P.mulberry32(42)().toFixed(6), '0.601104');
});

test('generated sequences have the requested size and alphabet, and a plasmid has features inside its sequence', () => {
  const r = P.mulberry32(5);
  assert.match(P.dnaString(r, 50), /^[ACGT]{50}$/);
  assert.match(P.dnaString(r, 10, 20, P.IUPAC), /^[A-Z]{10,20}$/);
  const d = P.plasmid(r);
  assert.ok(d.features.length >= 2 && d.features.every(f => f.from >= 0 && f.to <= d.seq.length && f.from < f.to));
  const m = P.mutate(r, 'ACGT'.repeat(100), 0.1);
  assert.ok(m !== 'ACGT'.repeat(100) && m.length > 300);
  assert.strictEqual(P.subset(r, [1, 2, 3, 4, 5], 3).length, 3);
});

test('the synthetic GenBank text parses back to the record it was made from', () => {
  const fmt = require('../app/js/core/formats.js');
  const doc = fmt.parseGenBank(P.syntheticGenBank(3, 3000, 4))[0];
  assert.strictEqual(doc.seq.length, 3000);
  assert.strictEqual(doc.features.length, 4);
  assert.strictEqual(dna.reverseComplement(dna.reverseComplement(doc.seq)), doc.seq);
});

test('the timing helper keeps the fastest run and returns the value', () => {
  const T = require('./lib/timing.js');
  const r = T.minOfRuns(() => 7, 3);
  assert.strictEqual(r.value, 7);
  assert.ok(r.ms >= 0 && Number.isFinite(r.ms));
  assert.strictEqual(T.median([3, 1, 2]), 2);
});
