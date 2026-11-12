const test = require('node:test');
const assert = require('node:assert');
const C = require('../app/js/core/coords.js');

// C01 to C10: the boundary cases of every convention (n = 100)
test('C01 base 1 and the last base', () => {
  assert.deepStrictEqual(C.fromOneBased(1, 1), { from: 0, to: 1 });
  assert.deepStrictEqual(C.fromOneBased(100, 100), { from: 99, to: 100 });
  assert.deepStrictEqual(C.toOneBased({ from: 0, to: 1 }), { start: 1, end: 1 });
  assert.deepStrictEqual(C.toOneBased({ from: 99, to: 100 }), { start: 100, end: 100 });
});
test('C02 the whole record', () => {
  assert.deepStrictEqual(C.fromInsdc(1, 100), { from: 0, to: 100 });
  assert.deepStrictEqual(C.toGff({ from: 0, to: 100 }), { start: 1, end: 100 });
  assert.deepStrictEqual(C.toZeroBasedHalfOpen({ from: 0, to: 100 }), [0, 100]);
});
test('C03 impossible 1-based input is refused', () => {
  assert.throws(() => C.fromOneBased(0, 3), RangeError);
  assert.throws(() => C.fromOneBased(10, 3), RangeError);
  assert.throws(() => C.fromOneBased(1.5, 3), RangeError);
  assert.throws(() => C.toOneBased({ from: 5, to: 5 }), RangeError);
  assert.throws(() => C.toOneBased({ from: 98, to: 3 }), RangeError);
});
test('C04 empty range at 0 and at n (0-based half open)', () => {
  assert.deepStrictEqual(C.fromZeroBasedHalfOpen(0, 0), { from: 0, to: 0 });
  assert.deepStrictEqual(C.fromZeroBasedHalfOpen(100, 100), { from: 100, to: 100 });
  assert.throws(() => C.fromZeroBasedHalfOpen(-1, 3), RangeError);
  assert.throws(() => C.fromZeroBasedHalfOpen(5, 3), RangeError);
});
test('C05 a site in the middle', () => {
  assert.deepStrictEqual(C.siteFromCaret(5, 6, 100, false), { from: 5, to: 5, site: true });
  assert.deepStrictEqual(C.siteToCaret(5, 100, false), { a: 5, b: 6 });
  assert.deepStrictEqual(C.siteToGff(5), { start: 5, end: 5 });
  assert.strictEqual(C.siteFromGff(5, 5, '5'), 5);
  assert.strictEqual(C.siteFromGff(5, 5, undefined), null);   // without the attribute it is a one-base feature
});
test('C06 a site at the origin of a circular record, and none on a linear one', () => {
  assert.deepStrictEqual(C.siteFromCaret(100, 1, 100, true), { from: 0, to: 0, site: true });
  assert.throws(() => C.siteFromCaret(100, 1, 100, false), RangeError);
  assert.throws(() => C.siteFromCaret(0, 1, 100, false), RangeError);
  assert.throws(() => C.siteFromCaret(5, 7, 100, true), RangeError);
  assert.deepStrictEqual(C.siteToCaret(0, 100, true), { a: 100, b: 1 });
  assert.deepStrictEqual(C.siteToCaret(100, 100, true), { a: 100, b: 1 });
  assert.strictEqual(C.siteToCaret(0, 100, false), null);
  assert.strictEqual(C.siteToCaret(100, 100, false), null);
  assert.deepStrictEqual(C.siteToGff(0), { start: 1, end: 1 });
});
test('C07 ranges over the origin split and join', () => {
  assert.deepStrictEqual(C.splitAtOrigin({ from: 98, to: 3 }, 100, 1), [{ from: 98, to: 100 }, { from: 0, to: 3 }]);
  assert.deepStrictEqual(C.splitAtOrigin({ from: 98, to: 3 }, 100, -1), [{ from: 0, to: 3 }, { from: 98, to: 100 }]);
  assert.deepStrictEqual(C.splitAtOrigin({ from: 5, to: 9 }, 100, -1), [{ from: 5, to: 9 }]);
  assert.deepStrictEqual(C.joinAtOrigin([{ from: 0, to: 3 }, { from: 98, to: 100 }], 100), { from: 98, to: 3 });
  assert.strictEqual(C.joinAtOrigin([{ from: 1, to: 3 }, { from: 98, to: 100 }], 100), null);
  assert.strictEqual(C.joinAtOrigin([{ from: 0, to: 3 }], 100), null);
});
test('C08 legacy 0-based inclusive primer sites', () => {
  assert.deepStrictEqual(C.fromZeroBasedInclusive(10, 29), { from: 10, to: 30 });
  assert.deepStrictEqual(C.toZeroBasedInclusive({ from: 10, to: 30 }), [10, 29]);
  assert.deepStrictEqual(C.toInsdc({ from: 10, to: 30 }), { start: 11, end: 30 });
  assert.throws(() => C.fromZeroBasedInclusive(5, 4), RangeError);
});
test('C09 VCF, SAM and BAM positions', () => {
  assert.deepStrictEqual(C.insertionToVcf(40), { pos: 40, anchor: 'left' });
  assert.deepStrictEqual(C.insertionToVcf(0), { pos: 1, anchor: 'right' });
  assert.strictEqual(C.insertionFromVcf(40, 'left'), 40);
  assert.strictEqual(C.insertionFromVcf(1, 'right'), 0);
  assert.deepStrictEqual(C.vcfRefToRange(40, 1), { from: 39, to: 40 });
  assert.deepStrictEqual(C.samToRange(1, 36), { from: 0, to: 36 });
  assert.deepStrictEqual(C.bamToRange(0, 36), { from: 0, to: 36 });
});
test('C10 screen text and typed positions', () => {
  assert.strictEqual(C.toUiText({ from: 100, to: 250 }, 3000), '101..250');
  assert.strictEqual(C.toUiText({ from: 2600, to: 50 }, 3000), '2601..3000, 1..50');
  assert.strictEqual(C.toUiText({ from: 5, to: 5 }, 100), 'between 5 and 6');
  assert.deepStrictEqual(C.fromUi(5, 5, 100, false), { from: 4, to: 5 });
  assert.deepStrictEqual(C.fromUi(90, 10, 100, true), { from: 89, to: 10 });
  assert.throws(() => C.fromUi(90, 10, 100, false), RangeError);
  assert.throws(() => C.fromUi(0, 10, 100, false), RangeError);
  assert.deepStrictEqual(C.normalize({ from: -2, to: 3 }, 100, true), { from: 98, to: 3 });
  assert.deepStrictEqual(C.normalize({ from: -2, to: 3 }, 100, false), { from: 0, to: 3 });
  assert.deepStrictEqual(C.normalize({ from: 10, to: 100 }, 100, true), { from: 10, to: 100 });
  assert.strictEqual(C.length({ from: 98, to: 3 }, 100), 5);
});

// P2: round trips for every range of every small length
test('P2 conversions round-trip for every range on small records', () => {
  for (const n of [1, 2, 5, 60, 61]) {
    for (let a = 0; a <= n; a++) {
      for (let b = a; b <= n; b++) {
        const r = { from: a, to: b };
        assert.deepStrictEqual(C.fromZeroBasedHalfOpen(...C.toZeroBasedHalfOpen(r)), r);
        if (b > a) {
          const o = C.toOneBased(r);
          assert.deepStrictEqual(C.fromOneBased(o.start, o.end), r);
          const z = C.toZeroBasedInclusive(r);
          assert.deepStrictEqual(C.fromZeroBasedInclusive(z[0], z[1]), r);
          assert.deepStrictEqual(C.bamToRange(a, b - a), r);
          assert.deepStrictEqual(C.samToRange(a + 1, b - a), r);
        }
      }
    }
    for (let b = 0; b <= n; b++) {
      for (const circ of [true, false]) {
        const c = C.siteToCaret(b, n, circ);
        if (!c) continue;
        const back = C.siteFromCaret(c.a, c.b, n, circ);
        assert.strictEqual(back.from, b === n ? 0 : b);
      }
      assert.strictEqual(C.insertionFromVcf(C.insertionToVcf(b).pos, C.insertionToVcf(b).anchor), b);
    }
    for (let a = 1; a <= n; a++) for (let b = 0; b < a; b++) {
      const r = { from: a, to: b };
      if (a >= n) continue;   // from === n is never produced
      const parts = C.splitAtOrigin(r, n, 1);
      assert.strictEqual(parts.length, 2);
      assert.deepStrictEqual(C.joinAtOrigin(parts, n), b === 0 ? null : r);
      assert.deepStrictEqual(C.joinAtOrigin(C.splitAtOrigin(r, n, -1), n), b === 0 ? null : r);
    }
  }
});
