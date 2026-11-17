// Replicate statistics (Wave 2 slice C, B5). Every expected number has its derivation beside it.
const test = require('node:test');
const assert = require('node:assert');
const R = require('../app/js/core/repstats.js');
const near = (a, b, tol, msg) => assert.ok(Math.abs(a - b) <= tol, (msg || '') + ' ' + a + ' vs ' + b);

test('B5.1 summarise: 2,4,4,4,5,5,7,9 has mean 5 and sample variance 32/7', () => {
  // deviations from 5: -3 -1 -1 -1 0 0 2 4, squares 9 1 1 1 0 0 4 16 = 32; sample variance 32/7
  const s = R.summarise([2, 4, 4, 4, 5, 5, 7, 9]);
  assert.strictEqual(s.n, 8); assert.strictEqual(s.mean, 5);
  near(s.sd, Math.sqrt(32 / 7), 1e-12); near(s.sem, Math.sqrt(32 / 7) / Math.sqrt(8), 1e-12); near(s.cv, Math.sqrt(32 / 7) / 5, 1e-12);
  // 95% interval: t(0.975, 7) = 2.3646 (standard table)
  near(s.ci.t, 2.36462, 1e-4); near(s.ci.lo, 5 - 2.36462 * s.sem, 1e-4);
});
test('B5.1 one value gives no SD, SEM or interval, and says why (never zero)', () => {
  const s = R.summarise([3]);
  assert.strictEqual(s.mean, 3); assert.strictEqual(s.sd, null); assert.strictEqual(s.sem, null); assert.strictEqual(s.ci, null); assert.match(s.reason, /at least two/);
  assert.strictEqual(R.summarise([]).mean, null);
  assert.strictEqual(R.summarise([0, 0]).cv, null, 'a mean of 0 has no coefficient of variation');
});
test('B5.2 tQuantile agrees with the closed forms for 1 and 2 degrees of freedom', () => {
  for (const p of [0.6, 0.75, 0.9, 0.975, 0.995]) {
    near(R.tQuantile(p, 1), Math.tan(Math.PI * (p - 0.5)), 1e-8 * Math.max(1, Math.tan(Math.PI * (p - 0.5))), 'df 1 p ' + p);       // the Cauchy distribution
    near(R.tQuantile(p, 2), (2 * p - 1) / Math.sqrt(2 * p * (1 - p)), 1e-9, 'df 2 p ' + p);                                            // closed form for 2 degrees of freedom
  }
  near(R.tCdf(1.5, 2), 0.5 + 1.5 / (2 * Math.sqrt(2 + 2.25)), 1e-12);
});
test('B5.2 tQuantile agrees with the standard table for 4, 10 and 30 degrees of freedom', () => {
  near(R.tQuantile(0.975, 4), 2.7764, 5e-4); near(R.tQuantile(0.975, 10), 2.2281, 5e-4); near(R.tQuantile(0.975, 30), 2.0423, 5e-4);
  near(R.tQuantile(0.025, 10), -2.2281, 5e-4);
});
test('B5.3 replicates asks biological or technical before giving any number', () => {
  const r = R.replicates([{ name: 'a', values: [1, 2, 3] }]);
  assert.strictEqual(r.needsKind, true); assert.match(r.prompt, /biological/); assert.match(r.prompt, /technical/); assert.strictEqual(r.groups, null);
  assert.strictEqual(R.replicates([], { kind: 'other' }).needsKind, true);
});
test('B5.3 nested technical values are averaged inside each biological unit first, n is the number of units', () => {
  // units: [1,3] mean 2, [5,7] mean 6, [9,11] mean 10 -> means 2, 6, 10: mean 6, SD 4
  const g = { name: 'treated', units: [{ name: 'mouse1', values: [1, 3] }, { name: 'mouse2', values: [5, 7] }, { name: 'mouse3', values: [9, 11] }] };
  const r = R.replicates([g], { kind: 'biological' });
  const s = r.groups[0];
  assert.strictEqual(s.n, 3); assert.strictEqual(s.mean, 6); near(s.sd, 4, 1e-12); assert.match(s.nIs, /biological units/);
  const t = R.replicates([g], { kind: 'technical' });
  assert.strictEqual(t.groups[0].n, 6, 'treated as technical values the six measurements are the n');
});
test('B5.4 technical replicates carry the warning', () => {
  const r = R.replicates([{ name: 'a', values: [1, 2, 3] }], { kind: 'technical' });
  assert.ok(r.warnings.some(w => /must not be read as an interval for a biological effect/.test(w)));
  assert.strictEqual(R.replicates([{ name: 'a', values: [1, 2, 3] }], { kind: 'biological' }).warnings.length, 0);
});
test('B5.5 non-numbers are listed and left out, never changed to zero', () => {
  const s = R.summarise([1, 'x', null, NaN, 3, '5']);
  assert.strictEqual(s.n, 3); assert.strictEqual(s.mean, 3); assert.strictEqual(s.leftOut.length, 3);
  const r = R.replicates([{ name: 'a', values: [1, 'x', 3] }], { kind: 'biological' });
  assert.ok(r.warnings.some(w => /left out/.test(w)));
});
test('B5.6 Welch: 1,2,3 against 2,4,6', () => {
  // A: mean 2, SD 1, n 3 -> var/n = 1/3.  B: mean 4, SD 2, n 3 -> 4/3.  SE = sqrt(5/3).  t = -2 / sqrt(5/3) = -1.549193.
  // df = (5/3)^2 / ((1/9)/2 + (16/9)/2) = (25/9) / (17/18) = 50/17
  const r = R.compare([1, 2, 3], [2, 4, 6]);
  near(r.t, -2 / Math.sqrt(5 / 3), 1e-12); near(r.df, 50 / 17, 1e-12); near(r.p, 2 * (1 - R.tCdf(Math.abs(r.t), r.df)), 1e-12);
  assert.ok(r.p > 0.2 && r.p < 0.3, 'p ' + r.p);
  assert.ok(R.compare([1], [2, 3]).error); assert.ok(R.compare([1, 1], [2, 2]).error);
});
