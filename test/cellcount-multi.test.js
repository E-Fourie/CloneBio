// The Cell Counter with several pictures: the mean count, its spread, and cells per mL from the mean (core/cellstats.js aggregate).
// Worked: counts 40, 50, 60 -> mean 50; deviations -10, 0, 10 -> sum of squares 200; sample variance 200 / 2 = 100; sd 10; sem 10 / sqrt(3) = 5.7735.
const test = require('node:test');
const assert = require('node:assert');
const C = require('../app/js/core/cellstats.js');
const near = (a, b, tol) => assert.ok(Math.abs(a - b) <= tol, a + ' vs ' + b);

test('multi: mean, sd, sem and n of three pictures', () => {
  const a = C.aggregate([{ name: 'a', count: 40 }, { name: 'b', count: 50 }, { name: 'c', count: 60 }]);
  assert.strictEqual(a.n, 3); assert.strictEqual(a.mean, 50); near(a.sd, 10, 1e-12); near(a.sem, 5.7735, 1e-4); assert.strictEqual(a.total, 150);
  assert.deepStrictEqual(a.excluded, []); assert.deepStrictEqual(a.stale, []);
});
test('multi: one picture has a mean and no sd', () => {
  const a = C.aggregate([{ name: 'a', count: 37 }]);
  assert.strictEqual(a.n, 1); assert.strictEqual(a.mean, 37); assert.strictEqual(a.sd, null); assert.strictEqual(a.sem, null);
});
test('multi: a picture with zero cells is a count and stays in the mean', () => {
  const a = C.aggregate([{ name: 'a', count: 0 }, { name: 'b', count: 10 }]);
  assert.strictEqual(a.n, 2); assert.strictEqual(a.mean, 5); near(a.sd, Math.sqrt(50), 1e-12); assert.deepStrictEqual(a.excluded, []);
});
test('multi: pictures not counted yet are left out and named', () => {
  const a = C.aggregate([{ name: 'a', count: 20 }, { name: 'b', count: null }, { name: 'c' }, { name: 'd', count: 30 }]);
  assert.strictEqual(a.n, 2); assert.strictEqual(a.mean, 25); assert.deepStrictEqual(a.excluded, ['b', 'c']);
});
test('multi: a count made with older settings stays in and is flagged', () => {
  const a = C.aggregate([{ name: 'a', count: 20, stale: true }, { name: 'b', count: 30 }]);
  assert.strictEqual(a.n, 2); assert.deepStrictEqual(a.stale, ['a']);
});
test('multi: nothing counted gives no mean and a message', () => {
  const a = C.aggregate([{ name: 'a', count: null }]);
  assert.strictEqual(a.n, 0); assert.strictEqual(a.mean, null); assert.ok(a.error); assert.deepStrictEqual(a.excluded, ['a']);
  assert.strictEqual(C.aggregate([]).n, 0);
});
test('multi: cells per mL from the mean equals the mean count over one square volume', () => {
  // Neubauer large square 1 x 1 x 0.1 mm = 0.1 uL; mean 50, dilution 2: 50 / 0.1 uL x 1000 x 2 = 1,000,000 per mL
  const a = C.aggregate([{ name: 'a', count: 40 }, { name: 'b', count: 60 }]);
  const r = C.concentrationOfMean(a, { squares: 1, dilution: 2, chamber: 'neubauer' });
  near(r.perMl, 1e6, 1e-6); assert.strictEqual(r.pictures, 2); assert.ok(r.loPerMl < r.perMl && r.hiPerMl > r.perMl);
  assert.match(r.notes[0], /Mean of 2 pictures/);
  const single = C.concentration({ count: 50, squares: 1, dilution: 2, chamber: 'neubauer' });
  near(single.perMl, r.perMl, 1e-6);
});
test('multi: concentration from the mean still demands the dilution and says when nothing is counted', () => {
  const a = C.aggregate([{ name: 'a', count: 5 }]);
  assert.strictEqual(C.concentrationOfMean(a, { squares: 1, dilution: '', chamber: 'neubauer' }).field, 'dilution');
  assert.strictEqual(C.concentrationOfMean(C.aggregate([]), { squares: 1, dilution: 1, chamber: 'neubauer' }).field, 'count');
});
