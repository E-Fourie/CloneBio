// Wave 3 slice D, B18: qPCR efficiency, relative quantification, reference-gene stability and melt peaks. Every expected value is worked in the test.
const test = require('node:test');
const assert = require('node:assert');
const Q = require('../app/js/core/qpcr.js');
const P = require('../app/js/core/plate.js');
const near = (a, b, tol, msg) => assert.ok(Math.abs(a - b) <= tol, (msg || '') + ' ' + a + ' vs ' + b);
const grp = (sample, target, values) => ({ sample, target, values, wells: values.map((_, i) => 'A' + (i + 1)), summary: null });

test('B18.1 efficiency from a slope: E = 10^(-1/slope); a slope of -3.3219 is a perfect doubling; zero gives none', () => {
  // log10(2) = 0.30103, so a ten-fold dilution costs 1 / 0.30103 = 3.321928 cycles when every cycle doubles the product
  near(Q.efficiencyFromSlope(-1 / Math.log10(2)).efficiency, 2, 1e-12); near(Q.efficiencyFromSlope(-1 / Math.log10(2)).percent, 100, 1e-9);
  near(Q.efficiencyFromSlope(-3.58).efficiency, Math.pow(10, 1 / 3.58), 1e-12); near(Q.efficiencyFromSlope(-3.58).efficiency, 1.9, 0.01);
  assert.strictEqual(Q.efficiencyFromSlope(0).efficiency, null); assert.ok(Q.efficiencyFromSlope(0).error);
});
test('B18.2 a standard curve regresses Cq on log10(quantity), gives r2, an efficiency and an interval from the slope\'s own error', () => {
  const exact = [1e6, 1e5, 1e4, 1e3, 1e2].map((q, i) => ({ quantity: q, cq: 14 + i * 3.321928094887362 }));
  const c = Q.standardCurve(exact);
  near(c.slope, -3.321928094887362, 1e-9); near(c.efficiency, 2, 1e-9); near(c.r2, 1, 1e-12); near(c.intercept, 14 + 6 * 3.321928094887362, 1e-6); assert.strictEqual(c.n, 5);
  assert.deepStrictEqual(c.warnings, []); near(c.interval.lo, 2, 1e-6); near(c.interval.hi, 2, 1e-6);
  // a noisy series worked by the textbook formulas: x = log10(quantity) = 0..3, Cq = 30.0, 26.5, 23.5, 20.0
  const xs = [0, 1, 2, 3], ys = [30, 26.5, 23.5, 20], mx = 1.5, my = (20 + 23.5 + 26.5 + 30) / 4;
  const sxx = xs.reduce((a, x) => a + (x - mx) ** 2, 0), sxy = xs.reduce((a, x, i) => a + (x - mx) * (ys[i] - my), 0), slope = sxy / sxx;
  const rss = ys.reduce((a, y, i) => a + (y - (my + slope * (xs[i] - mx))) ** 2, 0), se = Math.sqrt(rss / 2 / sxx);
  const n = Q.standardCurve(xs.map((x, i) => ({ quantity: Math.pow(10, x), cq: ys[i] })));
  near(n.slope, slope, 1e-12); near(n.slopeInterval.se, se, 1e-12); near(n.efficiency, Math.pow(10, -1 / slope), 1e-12);
  assert.ok(n.interval.lo < n.efficiency && n.efficiency < n.interval.hi); assert.ok(n.warnings.some(w => /Fewer than 5/.test(w)));
});
test('B18.2 a standard curve with fewer than 3 quantities, or only undetermined wells, is refused; undetermined points are listed, not counted', () => {
  assert.ok(Q.standardCurve([{ quantity: 10, cq: 20 }, { quantity: 100, cq: 17 }]).error);
  const c = Q.standardCurve([{ quantity: 1, cq: 30 }, { quantity: 10, cq: 26.7 }, { quantity: 100, cq: 23.4 }, { quantity: 1000, cq: null }, { quantity: 0, cq: 5 }]);
  assert.strictEqual(c.n, 3); assert.strictEqual(c.leftOut.length, 2);
  assert.ok(Q.standardCurve([{ quantity: 1, cq: 20 }, { quantity: 10, cq: 20 }, { quantity: 100, cq: 20 }]).error, 'a flat curve gives no efficiency');
  assert.match(Q.standardCurve([{ quantity: 1, cq: 20 }, { quantity: 10, cq: 23 }, { quantity: 100, cq: 26 }]).error, /positive/, 'Cq rising with quantity is refused');
  assert.ok(Q.standardCurve([1, 10, 100, 1000, 1e4].map((q, i) => ({ quantity: q, cq: 40 - i * 5 }))).warnings.some(w => /outside 90 to 110/.test(w)), 'an efficiency outside the range warns (and the range is UNVERIFIED)');
});
test('B18.3 relative quantification: with E = 2 it is 2^-ddCq; with E = 1.9 for the target it is 1.9^dCq over 2^dCq of the reference (Pfaffl)', () => {
  // target: calibrator 24, sample 22 (dCq = 2); reference: calibrator 20, sample 20 (dCq = 0). 2^2 / 2^0 = 4
  const groups = [grp('ctl', 'T', [24, 24]), grp('trt', 'T', [22, 22]), grp('ctl', 'R', [20, 20]), grp('trt', 'R', [20, 20])];
  const r = Q.relativeQuant(groups, { targets: ['T'], references: ['R'], calibrator: 'ctl' });
  near(r.rows.find(x => x.sample === 'trt').ratio, 4, 1e-12); near(r.rows.find(x => x.sample === 'trt').log2Ratio, 2, 1e-12); assert.strictEqual(r.rows.find(x => x.sample === 'ctl').ratio, 1);
  assert.ok(r.notes.some(n => /assumed/.test(n)), 'the assumed efficiency is stated');
  const e = Q.relativeQuant(groups, { targets: ['T'], references: ['R'], calibrator: 'ctl', efficiencies: { T: 1.9, R: 2 } });
  near(e.rows.find(x => x.sample === 'trt').ratio, 1.9 * 1.9, 1e-12);
  // Livak form for arbitrary values: 2^-((Ct_t,s - Ct_r,s) - (Ct_t,c - Ct_r,c))
  const g2 = [grp('c', 'T', [25.3]), grp('s', 'T', [21.1]), grp('c', 'R', [18.2]), grp('s', 'R', [19.4])];
  near(Q.relativeQuant(g2, { targets: ['T'], references: ['R'], calibrator: 'c' }).rows.find(x => x.sample === 's').ratio, Math.pow(2, -((21.1 - 19.4) - (25.3 - 18.2))), 1e-12);
});
test('B18.3 the spread of a ratio is carried through in log space from the replicate standard deviations', () => {
  // each of the four means has SD 0.5 (values 0.5 apart: sd = 0.5/sqrt(2) * ... worked by the code and by hand below)
  const v = (m) => [m - 0.25, m + 0.25], sd = Math.sqrt(2 * 0.25 * 0.25);   // sample SD of two values 0.5 apart
  const groups = [grp('c', 'T', v(24)), grp('s', 'T', v(22)), grp('c', 'R', v(20)), grp('s', 'R', v(20))];
  const row = Q.relativeQuant(groups, { targets: ['T'], references: ['R'], calibrator: 'c' }).rows.find(x => x.sample === 's');
  const s = Math.sqrt(4 * sd * sd);   // four independent terms
  near(row.range.lo, 4 * Math.pow(2, -s), 1e-9); near(row.range.hi, 4 * Math.pow(2, s), 1e-9);
  const single = Q.relativeQuant([grp('c', 'T', [24]), grp('s', 'T', [22]), grp('c', 'R', [20]), grp('s', 'R', [20])], { targets: ['T'], references: ['R'], calibrator: 'c' }).rows.find(x => x.sample === 's');
  assert.strictEqual(single.range, null); assert.match(single.reason, /single replicate/);
});
test('B18.4 several reference genes are combined by their geometric mean', () => {
  // reference quantities of the sample against the calibrator: R1 = 2^(20-19) = 2, R2 = 2^(20-21) = 0.5; geometric mean = 1
  const groups = [grp('c', 'T', [24, 24]), grp('s', 'T', [22, 22]), grp('c', 'R1', [20, 20]), grp('s', 'R1', [19, 19]), grp('c', 'R2', [20, 20]), grp('s', 'R2', [21, 21])];
  near(Q.relativeQuant(groups, { targets: ['T'], references: ['R1', 'R2'], calibrator: 'c' }).rows.find(x => x.sample === 's').ratio, 4, 1e-12);
  const one = Q.relativeQuant(groups, { targets: ['T'], references: ['R1'], calibrator: 'c' }).rows.find(x => x.sample === 's').ratio;
  near(one, 4 / 2, 1e-12);
});
test('B18.5 an undetermined or missing Cq is never replaced by a number: the sample gets no ratio and the reason', () => {
  const groups = [grp('c', 'T', [24, 24]), grp('s', 'T', []), grp('c', 'R', [20, 20]), grp('s', 'R', [20, 20])];
  const row = Q.relativeQuant(groups, { targets: ['T'], references: ['R'], calibrator: 'c' }).rows.find(x => x.sample === 's');
  assert.strictEqual(row.ratio, null); assert.match(row.reason, /T has no Cq in s/);
  const rows = P.qpcrGroups(P.parseQpcrText('Well,Sample,Target,Cq\nA1,c,T,24\nA2,c,T,24\nA3,s,T,Undetermined\nA4,c,R,20\nA5,s,R,20\n').rows);
  assert.strictEqual(Q.relativeQuant(rows, { targets: ['T'], references: ['R'], calibrator: 'c' }).rows.find(x => x.sample === 's').ratio, null);
});
test('B18.5 choices that make no sense are refused: no reference, no calibrator, a gene as both, an efficiency above 2 noted', () => {
  const g = [grp('c', 'T', [24]), grp('c', 'R', [20])];
  assert.ok(Q.relativeQuant(g, { targets: ['T'], references: [], calibrator: 'c' }).error); assert.ok(Q.relativeQuant(g, { targets: ['T'], references: ['R'] }).error);
  assert.ok(Q.relativeQuant(g, { targets: ['T'], references: ['T'], calibrator: 'c' }).error); assert.ok(Q.relativeQuant(g, { targets: ['T'], references: ['R'], calibrator: 'zz' }).error);
  assert.ok(Q.relativeQuant(g, { targets: ['T'], references: ['R'], calibrator: 'c', efficiencies: { T: 2.4, R: 2 } }).notes.some(n => /above 2/.test(n)));
});
test('B18.6 reference-gene stability M (geNorm): parallel genes score best, the odd gene is dropped first, and the last two cannot be told apart', () => {
  // A and B differ by a constant, so the ratio A/B is the same in every sample (SD 0). C wanders.
  // Relative quantities (E = 2) as log2: A = 0, -1, -2, -3 and C = 0, -3, -1, -2; the A - C differences are 0, 2, -1, -1 with sample SD sqrt(6/3) = sqrt 2.
  const cq = { A: [20, 21, 22, 23], B: [25, 26, 27, 28], C: [20, 23, 21, 22] }, groups = [];
  ['s1', 's2', 's3', 's4'].forEach((s, i) => { for (const g of ['A', 'B', 'C']) groups.push(grp(s, g, [cq[g][i], cq[g][i]])); });
  const r = Q.geNorm(groups, { genes: ['A', 'B', 'C'] });
  assert.strictEqual(r.ranking[2].gene, 'C'); near(r.ranking[2].m, Math.SQRT2, 1e-12);
  near(r.steps[0].m.find(x => x.gene === 'A').m, Math.SQRT2 / 2, 1e-12); near(r.steps[0].m.find(x => x.gene === 'B').m, Math.SQRT2 / 2, 1e-12);
  near(r.ranking[0].m, 0, 1e-12); near(r.ranking[1].m, 0, 1e-12); assert.match(r.ranking[0].note, /cannot be told apart/);
  assert.ok(Q.geNorm(groups, { genes: ['A', 'B'] }).error, 'two genes are not enough to judge');
  const missing = groups.filter(x => !(x.sample === 's4' && x.target === 'B')); const d = Q.geNorm(missing, { genes: ['A', 'B', 'C'] });
  assert.strictEqual(d.dropped[0].sample, 's4'); assert.strictEqual(d.samples.length, 3);
});
test('B18.7 melt data are read from a well, temperature and signal table; a table that is not understood is refused with the words accepted', () => {
  const m = Q.parseMeltText('Instrument export\nWell,Temperature,-d(RFU)/dT\nA1,70.0,0.1\nA1,70.5,0.4\nA2,70.0,0.2\n');
  assert.strictEqual(m.kind, 'derivative'); assert.deepStrictEqual(m.wells.A1, [{ temp: 70, value: 0.1 }, { temp: 70.5, value: 0.4 }]); assert.strictEqual(m.preamble.length, 1);
  assert.strictEqual(Q.parseMeltText('Well;Temp;RFU\nA1;70,5;1200\n').wells.A1[0].temp, 70.5);
  assert.strictEqual(Q.parseMeltText('Well,Temperature,Fluorescence\nA1,70,5\n').kind, 'fluorescence');
  assert.throws(() => Q.parseMeltText('a,b,c\n1,2,3\n'), e => e.code === 'UNKNOWN_HEADER' && /UNVERIFIED/.test(e.message) && /Temperature headers accepted/.test(e.message));
  assert.throws(() => Q.parseMeltText('Well,Temperature,RFU\nA1,hot,5\n'), e => e.code === 'BAD_VALUE');
});
test('B18.8 a melt peak is called from fluorescence or from its derivative, at the right temperature, with single and multiple calls and the expected-Tm check', () => {
  // F(T) = 1 / (1 + exp((T - 80) / 0.5)) falls in a logistic step; -dF/dT is a bell centred exactly on 80
  const fluo = []; for (let T = 70; T <= 90.0001; T += 0.2) fluo.push({ temp: Number(T.toFixed(1)), value: 1 / (1 + Math.exp((T - 80) / 0.5)) });
  const r = Q.callPeaks(fluo, { kind: 'fluorescence', expectedTm: 80.4 });
  assert.strictEqual(r.call, 'single'); near(r.peaks[0].tm, 80, 0.05); assert.strictEqual(r.matchesExpected, true); assert.ok(r.notes.some(n => /central differences/.test(n)));
  assert.strictEqual(Q.callPeaks(fluo, { kind: 'fluorescence', expectedTm: 83 }).matchesExpected, false);
  const bell = (c, h) => T => h * Math.exp(-((T - c) ** 2) / (2 * 0.6 ** 2)), d = [];
  for (let T = 70; T <= 90.0001; T += 0.2) d.push({ temp: Number(T.toFixed(1)), value: bell(84.5, 1)(T) + bell(76, 0.5)(T) });
  const two = Q.callPeaks(d, { kind: 'derivative' });
  assert.strictEqual(two.call, 'multiple'); near(two.peaks[0].tm, 84.5, 0.1); near(two.peaks[1].tm, 76, 0.1); assert.ok(two.peaks[0].relHeight === 1 && two.peaks[1].relHeight < 0.6);
  const small = d.map(p => ({ temp: p.temp, value: bell(84.5, 1)(p.temp) + bell(76, 0.1)(p.temp) }));
  assert.strictEqual(Q.callPeaks(small, { kind: 'derivative' }).call, 'single', 'a peak under 20 percent of the tallest is not called (an UNVERIFIED setting)');
  assert.strictEqual(Q.callPeaks(small, { kind: 'derivative', minRelHeight: 0.05 }).call, 'multiple');
  assert.strictEqual(Q.callPeaks(d.map(p => ({ temp: p.temp, value: 0 })), { kind: 'derivative' }).call, 'none');
  assert.ok(Q.callPeaks(d.slice(0, 3), {}).error);
});
test('B18.9 the efficiency range, the peak settings and the tolerance are marked UNVERIFIED with no source; the assumed efficiency is named an assumption', () => {
  for (const k of ['efficiencyRange', 'minRelHeight', 'tmTolerance', 'smoothingPoints']) { assert.strictEqual(Q.DEFAULTS[k].status, 'UNVERIFIED', k); assert.strictEqual(Q.DEFAULTS[k].source, null, k); }
  assert.strictEqual(Q.DEFAULTS.defaultEfficiency.status, 'assumption');
});
