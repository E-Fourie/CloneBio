// Cell counter additions (Wave 2 slice C, B13): viability, colony counting and CFU, confluence, size distribution.
const test = require('node:test');
const assert = require('node:assert');
const C = require('../app/js/core/cellstats.js');
const near = (a, b, tol, msg) => assert.ok(Math.abs(a - b) <= tol, (msg || '') + ' ' + a + ' vs ' + b);

test('B13.1 Wilson interval for 90 of 100: 0.8256 to 0.9448', () => {
  // z = 1.959964, n = 100, p = 0.9.  centre = (p + z^2/2n) / (1 + z^2/n) = (0.9 + 0.019207) / 1.038415 = 0.885204
  // half = z sqrt(p(1-p)/n + z^2/4n^2) / (1 + z^2/n) = 1.959964 sqrt(0.0009 + 0.00000960) / 1.038415 = 0.059567
  const v = C.viability({ live: 90, dead: 10 });
  assert.strictEqual(v.total, 100); near(v.viability, 0.9, 1e-12); near(v.lo, 0.885204 - 0.059567, 2e-5); near(v.hi, 0.885204 + 0.059567, 2e-5);
  near(v.lo, 0.8256, 1e-4); near(v.hi, 0.9448, 1e-4);
  assert.match(v.citation, /Wilson/); assert.match(v.citation, /Trypan/i);
});
test('B13.1 viability refuses empty and bad counts; gives cells per mL when a chamber is named', () => {
  assert.ok(C.viability({ live: 0, dead: 0 }).error); assert.ok(C.viability({ live: -1, dead: 2 }).error); assert.ok(C.viability({ live: 1.5, dead: 2 }).error);
  // 80 live and 20 dead = 100 cells in one large square (1 mm x 1 mm x 0.1 mm = 0.1 uL) at dilution 2: 100 / 0.1 uL * 1000 * 2 = 2.0e6 per mL; live 1.6e6
  const v = C.viability({ live: 80, dead: 20, chamber: 'neubauer', squares: 1, dilution: 2 });
  near(v.totalConc.perMl, 2e6, 1e-6); near(v.liveConc.perMl, 1.6e6, 1e-6);
  const nodil = C.viability({ live: 80, dead: 20, chamber: 'neubauer', squares: 1 });
  near(nodil.viability, 0.8, 1e-12); assert.strictEqual(nodil.liveConc, null); assert.strictEqual(nodil.concentrationError.field, 'dilution', 'a dilution is never assumed: cells per mL are refused with the reason, the proportion stands');
  assert.strictEqual(C.wilson(0, 10).lo, 0); assert.strictEqual(C.wilson(10, 10).hi, 1);
});
test('B13.2 CFU: plates of 40 and 60 colonies, 0.1 mL each, dilution factor 1e4 give 5.0e6 per mL', () => {
  // total 100 colonies over 2 x 0.1 mL = 0.2 mL is 500 per mL, times 1e4
  const r = C.cfu({ colonies: [40, 60], volumePlatedMl: 0.1, dilutionFactor: 1e4 });
  near(r.cfuPerMl, 5e6, 1e-3); assert.strictEqual(r.total, 100); assert.deepStrictEqual(r.outsideRange, []);
  const iv = C.poissonInterval(100); near(r.loPerMl, iv.lo * 1e4 / 0.2, 1e-3); near(r.hiPerMl, iv.hi * 1e4 / 0.2, 1e-3);
  assert.match(r.citation, /Bacteriological Analytical Manual/); assert.doesNotMatch(r.citation, /UNVERIFIED/);
});
test('B13.2 CFU flags plates outside the countable range and never reports zero as a number', () => {
  const r = C.cfu({ colonies: [5, 120, 400], volumePlatedMl: 0.1, dilutionFactor: 100 });
  assert.deepStrictEqual(r.outsideRange, [0, 2]); assert.ok(r.notes.some(n => /Plate 1 has 5 colonies/.test(n)));
  const z = C.cfu({ colonies: [0, 0], volumePlatedMl: 0.1, dilutionFactor: 10 });
  assert.strictEqual(z.upperLimitOnly, true); assert.ok(z.hiPerMl > 0); assert.ok(z.notes.some(n => /upper limit/.test(n)));
  assert.ok(C.cfu({ colonies: [], volumePlatedMl: 0.1, dilutionFactor: 10 }).error);
  assert.ok(C.cfu({ colonies: [3], volumePlatedMl: 0, dilutionFactor: 10 }).error);
  assert.ok(C.cfu({ colonies: [3], volumePlatedMl: 0.1 }).error, 'the dilution factor is required');
  assert.strictEqual(C.COUNTABLE_RANGE.status, 'VERIFIED'); assert.deepStrictEqual([C.COUNTABLE_RANGE.lo, C.COUNTABLE_RANGE.hi], [30, 300]); assert.ok(C.COUNTABLE_RANGE.others.some(o => o.lo === 15 && o.hi === 300) && C.COUNTABLE_RANGE.others.some(o => o.lo === 25 && o.hi === 250)); assert.ok(!/UNVERIFIED|from memory/.test(JSON.stringify(C.METHODS)));
});
test('B13.3 confluence is covered over total, with its description', () => {
  assert.strictEqual(C.confluence({ coveredPixels: 250, totalPixels: 1000 }).percent, 25);
  assert.match(C.confluence({ coveredPixels: 1, totalPixels: 2 }).description, /not a segmentation/);
  assert.ok(C.confluence({ coveredPixels: 1, totalPixels: 0 }).error); assert.ok(C.confluence({ coveredPixels: 5, totalPixels: 4 }).error); assert.ok(C.confluence({ coveredPixels: -1, totalPixels: 4 }).error);
});
test('B13.4 size distribution: moments, bins that add up to n, units only when calibrated', () => {
  // 2, 4, 4, 4, 5, 5, 7, 9: mean 5, median 4.5, sample SD sqrt(32/7); bin width 2: [0,2) 0, [2,4) 1, [4,6) 5 (4,4,4,5,5), [6,8) 1, [8,10) 1
  const d = C.sizeDistribution([2, 4, 4, 4, 5, 5, 7, 9], { binWidth: 2 });
  assert.strictEqual(d.n, 8); assert.strictEqual(d.mean, 5); assert.strictEqual(d.median, 4.5); near(d.sd, Math.sqrt(32 / 7), 1e-12);
  assert.deepStrictEqual(d.bins.map(b => b.count), [0, 1, 5, 1, 1]); assert.strictEqual(d.unit, 'px'); assert.strictEqual(d.calibrated, false);
  const u = C.sizeDistribution([2, 4], { binWidth: 1, umPerPixel: 0.5 });
  assert.strictEqual(u.unit, 'um'); assert.strictEqual(u.min, 1); assert.strictEqual(u.max, 2); assert.strictEqual(u.bins.reduce((t, b) => t + b.count, 0), 2);
  assert.ok(C.sizeDistribution([]).error);
  const auto = C.sizeDistribution([3, 8, 12, 25]); assert.strictEqual(auto.bins.reduce((t, b) => t + b.count, 0), 4); assert.ok(auto.binWidth > 0);
});
test('B13.5 every method is cited in METHODS', () => {
  for (const k of ['wilson', 'garwood', 'trypan', 'cfu', 'confluence']) assert.ok(C.METHODS[k] && C.METHODS[k].length > 20, k);
});
