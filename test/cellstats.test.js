// B11: exact Poisson interval, chamber rules, required fields, dispersion. Spec W1-06 R-B11.1 to R-B11.6.
// Method: Garwood (1936), Biometrika 28:437-442 (exact limits from the Poisson tail equations).
const test = require('node:test');
const assert = require('node:assert');
const S = require('../app/js/core/cellstats.js');

// An independent check that does not use the gamma functions: the Poisson probabilities added up term by term.
const pmfSum = (k, m) => { let t = Math.exp(-m), s = t; for (let i = 1; i <= k; i++) { t *= m / i; s += t; } return s; };   // P(X <= k)

test('R-B11.1 k = 0: lower 0, upper -ln(alpha/2) = 3.6889 at 95%', () => {
  const r = S.poissonInterval(0);
  assert.strictEqual(r.lo, 0);
  assert.ok(Math.abs(r.hi - -Math.log(0.025)) < 1e-9, String(r.hi));
  assert.ok(Math.abs(r.hi - 3.6889) < 1e-4);
  assert.ok(Math.abs(S.poissonInterval(0, 0.99).hi - -Math.log(0.005)) < 1e-9, '99%: 5.2983');
});

test('R-B11.1 k = 1: lower -ln(1 - alpha/2) = 0.025318, upper solves e^-m (1 + m) = 0.025, which is 5.5716', () => {
  const r = S.poissonInterval(1);
  assert.ok(Math.abs(r.lo - -Math.log(0.975)) < 1e-9, String(r.lo));
  assert.ok(Math.abs(r.hi - 5.5716) < 1e-4, String(r.hi));
  assert.ok(Math.abs(Math.exp(-r.hi) * (1 + r.hi) - 0.025) < 1e-12);
});

test('R-B11.1 the tail probabilities at the limits equal alpha/2 (checked by summing the Poisson terms directly)', () => {
  for (const k of [2, 5, 10, 37, 100, 400]) for (const level of [0.9, 0.95, 0.99]) {
    const { lo, hi } = S.poissonInterval(k, level), t = (1 - level) / 2;
    assert.ok(Math.abs(pmfSum(k, hi) - t) < 1e-9, 'upper k=' + k + ' ' + level + ': ' + pmfSum(k, hi));
    assert.ok(Math.abs((1 - pmfSum(k - 1, lo)) - t) < 1e-9, 'lower k=' + k + ' ' + level);
    assert.ok(lo < k && k < hi);
  }
});

test('R-B11.1 values of the exact 95% interval as they are commonly tabulated (to 3 decimals): k = 5 is 1.623 to 11.668, k = 10 is 4.795 to 18.390', () => {
  const a = S.poissonInterval(5), b = S.poissonInterval(10);
  assert.ok(Math.abs(a.lo - 1.623) < 1e-3 && Math.abs(a.hi - 11.668) < 1e-3, JSON.stringify(a));
  assert.ok(Math.abs(b.lo - 4.795) < 1e-3 && Math.abs(b.hi - 18.390) < 1e-3, JSON.stringify(b));
});

test('R-B11.1 bad input is refused', () => {
  assert.throws(() => S.poissonInterval(-1), /whole number/);
  assert.throws(() => S.poissonInterval(2.5), /whole number/);
  assert.throws(() => S.poissonInterval(3, 1), /between 0 and 1/);
});

test('R-B11.5 the chi-square tail agrees with closed forms: 2 df is e^(-x/2), 4 df is e^(-x/2) (1 + x/2), 1 df at 3.841459 is 0.05', () => {
  for (const x of [0.5, 2, 5, 11.3, 30]) {
    assert.ok(Math.abs(S.chi2Upper(x, 2) - Math.exp(-x / 2)) < 1e-12, 'df 2 at ' + x);
    assert.ok(Math.abs(S.chi2Upper(x, 4) - Math.exp(-x / 2) * (1 + x / 2)) < 1e-12, 'df 4 at ' + x);
  }
  assert.ok(Math.abs(S.chi2Upper(3.841459, 1) - 0.05) < 1e-6);
  assert.strictEqual(S.chi2Upper(0, 3), 1);
});

test('R-B11.4 chambers carry their dimensions and the boundary rule; a square holds side x side x depth microlitres', () => {
  const ids = S.chambers.map(c => c.id);
  assert.deepStrictEqual(ids, ['neubauer', 'neubauer-s', 'fuchs', 'custom']);
  assert.ok(Math.abs(S.squareVolumeUl(1, 0.1) - 0.1) < 1e-15);
  assert.ok(Math.abs(S.squareVolumeUl(0.25, 0.1) - 0.00625) < 1e-15);
  assert.ok(Math.abs(S.squareVolumeUl(1, 0.2) - 0.2) < 1e-15);
  S.chambers.forEach(c => assert.match(c.rule, /more than 25% of it lies inside the square/));
});

test('R-B11.3 100 cells in one large square at dilution 1 is 1.0e6 per mL; dilution and squares scale it', () => {
  const r = S.concentration({ count: 100, squares: 1, dilution: 1, chamber: 'neubauer' });
  assert.strictEqual(r.perMl, 1e6); assert.ok(Math.abs(r.volumeUl - 0.1) < 1e-15);
  assert.ok(Math.abs(S.concentration({ count: 100, squares: 1, dilution: 2, chamber: 'neubauer' }).perMl - 2e6) < 1e-6, '1:1 trypan blue');
  assert.ok(Math.abs(S.concentration({ count: 400, squares: 4, dilution: 1, chamber: 'neubauer' }).perMl - 1e6) < 1e-6);
  assert.ok(Math.abs(S.concentration({ count: 25, squares: 4, dilution: 1, chamber: 'neubauer-s' }).perMl - 25 / (4 * 0.00625) * 1000) < 1e-3, '1.0e6 per mL again');
  // the interval scales the same way as the count
  const iv = S.poissonInterval(100);
  assert.ok(Math.abs(r.loPerMl - iv.lo * 1e4) < 1e-6 && Math.abs(r.hiPerMl - iv.hi * 1e4) < 1e-6);
  assert.ok(r.loPerMl < 1e6 && 1e6 < r.hiPerMl);
  assert.ok(r.notes.some(n => /counting only/.test(n)));
});

test('R-B11.2 every field is required: dilution is never assumed, a custom chamber needs its depth and side', () => {
  const ok = { count: 100, squares: 1, dilution: 1, chamber: 'neubauer' };
  for (const [field, bad] of [['count', -1], ['count', 2.5], ['count', ''], ['squares', 0], ['squares', undefined], ['dilution', undefined], ['dilution', ''], ['dilution', 0.5], ['dilution', 0], ['chamber', 'nope']]) {
    const r = S.concentration(Object.assign({}, ok, { [field]: bad }));
    assert.strictEqual(r.field, field, field + ' = ' + bad); assert.ok(r.error);
  }
  assert.match(S.concentration({ count: 5, squares: 1, dilution: 1, chamber: 'custom' }).error, /depth/);
  assert.strictEqual(S.concentration({ count: 5, squares: 1, dilution: 1, chamber: 'custom', depthMm: 0.1 }).field, 'sideMm');
  const c = S.concentration({ count: 100, squares: 1, dilution: 1, chamber: 'custom', depthMm: 0.2, sideMm: 1 });
  assert.strictEqual(c.perMl, 5e5, 'a custom 1 mm x 1 mm x 0.2 mm square holds 0.2 uL');
  // a depth entered for a listed chamber is used (a worn or different slide), not silently replaced
  assert.strictEqual(S.concentration({ count: 100, squares: 1, dilution: 1, chamber: 'neubauer', depthMm: 0.2 }).perMl, 5e5);
  assert.strictEqual(S.concentration(null).field, 'count');
});

test('R-B11.6 a small count is flagged: half-width above 20% of the count', () => {
  const few = S.concentration({ count: 9, squares: 1, dilution: 1, chamber: 'neubauer' });
  assert.ok(few.lowCount); assert.ok(few.relHalfWidth > 0.2); assert.match(few.notes[0], /Only 9 cells/);
  const plenty = S.concentration({ count: 400, squares: 4, dilution: 1, chamber: 'neubauer' });
  assert.ok(!plenty.lowCount, 'half-width ' + plenty.relHalfWidth); assert.ok(plenty.relHalfWidth < 0.11);
  const zero = S.concentration({ count: 0, squares: 1, dilution: 1, chamber: 'neubauer' });
  assert.ok(zero.lowCount); assert.strictEqual(zero.perMl, 0); assert.match(zero.notes[0], /below/);
});

test('R-B11.5 the index of dispersion: counts 5, 10, 15 are mean 10, chi-square 5 on 2 df, p = e^-2.5 = 0.082 (not flagged); 0, 10, 20 give chi-square 20, p = e^-10 (flagged)', () => {
  const a = S.dispersion([5, 10, 15]);
  assert.strictEqual(a.mean, 10); assert.strictEqual(a.chi2, 5); assert.strictEqual(a.df, 2); assert.strictEqual(a.variance, 25); assert.strictEqual(a.index, 2.5);
  assert.ok(Math.abs(a.p - Math.exp(-2.5)) < 1e-12); assert.ok(!a.overdispersed); assert.strictEqual(a.note, null);
  const b = S.dispersion([0, 10, 20]);
  assert.strictEqual(b.chi2, 20); assert.ok(Math.abs(b.p - Math.exp(-10)) < 1e-12); assert.ok(b.overdispersed); assert.match(b.note, /mix the sample again/);
  assert.ok(!S.dispersion([10, 10, 10]).overdispersed); assert.strictEqual(S.dispersion([10, 10, 10]).p, 1);
  assert.match(S.dispersion([7]).error, /Two or more/);
  assert.ok(!S.dispersion([0, 0, 0]).overdispersed);
  assert.ok(S.dispersion([5, 10, 15], { alpha: 0.1 }).overdispersed, 'the level is an option');
});

test('R-B11.5 counts that really are Poisson are rarely flagged (seeded, 200 sets of 6 squares at mean 40: about 5% flagged)', () => {
  let s = 12345; const rnd = () => { s = (Math.imul(s, 1664525) + 1013904223) >>> 0; return s / 4294967296; };
  const pois = m => { const L = Math.exp(-m); let k = 0, p = 1; do { k++; p *= rnd(); } while (p > L); return k - 1; };   // Knuth's method, fine at this mean
  let flagged = 0; for (let i = 0; i < 200; i++) if (S.dispersion(Array.from({ length: 6 }, () => pois(40))).overdispersed) flagged++;
  assert.ok(flagged <= 20, 'flagged ' + flagged + ' of 200');
});
