// Wave 1 spec 04, C2: the nearest-neighbour fold behind the hairpin, self-dimer and 3' stability numbers.
const test = require('node:test');
const assert = require('node:assert');
const fold = require('../app/js/core/fold.js');
const thermo = require('../app/js/core/thermo.js');
const P = require('../app/js/core/primers.js');

const close = (a, b, eps = 1e-3) => assert.ok(Math.abs(a - b) < eps, a + ' vs ' + b);

test('a perfect hairpin: stem 6, loop 4, energy is five stacks plus the loop value, summed by hand from thermo.js', () => {
  const h = fold.hairpin('GCGCGCAAAAGCGCGC');
  assert.strictEqual(h.stem, 6);
  assert.strictEqual(h.loop, 4);
  assert.strictEqual(h.structure, '((((((....))))))');
  const stacks = ['GC', 'CG', 'GC', 'CG', 'GC'].reduce((s, d) => s + thermo.stackDG(d[0], d[1]), 0);
  close(h.dg, stacks + fold.LOOP[4]);       // no terminal A-T pair in this stem, so no 0.05 term
  assert.ok(h.dg < -7 && h.dg > -8);
});

test('a terminal A-T pair at the end of the stem costs 0.05', () => {
  const plain = fold.hairpin('GCGCGCAAAAGCGCGC'), withAT = fold.hairpin('ATGCGCAAAAGCGCAT');
  assert.strictEqual(withAT.stem, 6);
  const stacks = ['AT', 'TG', 'GC', 'CG', 'GC'].reduce((s, d) => s + thermo.stackDG(d[0], d[1]), 0);
  close(withAT.dg, stacks + fold.LOOP[4] + 0.05);
  assert.ok(withAT.dg > plain.dg);
});

test('a sequence with no way to make 3 pairs and a loop has no hairpin', () => {
  assert.deepStrictEqual(fold.hairpin('AAAAAAAAAAAAAAAAAA').pairs, []);
  assert.strictEqual(fold.hairpin('AAAAAAAAAAAAAAAAAA').dg, 0);
  assert.strictEqual(fold.hairpin('ACG').dg, 0);
});

test('one internal mismatch is allowed and makes the hairpin less stable', () => {
  const perfect = fold.hairpin('GCGCGCAAAAGCGCGC'), mm = fold.hairpin('GCGAGCAAAAGCGCGC');
  assert.ok(mm.dg > perfect.dg, 'a mismatch is less stable');
  assert.ok(mm.stem >= 3);
});

test('self-dimer: GCGCGC pairs with itself on all six bases, 3 prime end included', () => {
  const d = fold.dimer('GCGCGC', 'GCGCGC');
  assert.strictEqual(d.length, 6);
  assert.strictEqual(d.endsAt3, true);
  const stacks = ['GC', 'CG', 'GC', 'CG', 'GC'].reduce((s, x) => s + thermo.stackDG(x[0], x[1]), 0);
  close(d.dg, stacks + fold.LIMITS.init);
});

test('dimer of two different oligos finds the complementary stretch and says whether the 3 prime end of the first takes part', () => {
  const d = fold.dimer('AAAAGCGC', 'GCGCTTTT');
  assert.strictEqual(d.length, 8);
  assert.strictEqual(d.endsAt3, true);
  const noEnd = fold.dimer('GCGCGCAAAAAAAA', 'GCGCGC');
  assert.strictEqual(noEnd.endsAt3, false, 'the stretch is at the 5 prime side only');
});

test('3 prime stability is the duplex energy of the last five bases and is stickier for G/C than A/T', () => {
  close(fold.threePrimeStability('TTTTTACGTG'), thermo.duplexDG('ACGTG'));
  assert.ok(fold.threePrimeStability('AAAAAGCGCG') < fold.threePrimeStability('GGGGGATATA'));
  assert.strictEqual(fold.threePrimeStability('A'), 0);
});

test('the old primers.js names still work with the old shapes, and describe() adds threePrime', () => {
  const h = P.hairpinEstimate('GCGCGCAAAAGCGCGC'), d = P.dimerEstimate('GCGCGC', 'GCGCGC');
  assert.deepStrictEqual(Object.keys(h).sort(), ['dg', 'loop', 'stem']);
  assert.deepStrictEqual(Object.keys(d).sort(), ['dg', 'endsAt3', 'length']);
  const x = P.describe('GTAAAACGACGGCCAGT');
  assert.strictEqual(typeof x.threePrime, 'number');
  assert.deepStrictEqual(x.warnings, []);
  assert.match(P.describe('ACGTACGTACGGGCGCG').warnings.join('|'), /very stable|very strong|self-dimer/);
});

test('the fold is deterministic', () => {
  assert.deepStrictEqual(fold.hairpin('GCGCGCAAAAGCGCGC'), fold.hairpin('GCGCGCAAAAGCGCGC'));
  assert.deepStrictEqual(fold.dimer('ACGTGCCA', 'TGGCACGT'), fold.dimer('ACGTGCCA', 'TGGCACGT'));
});
