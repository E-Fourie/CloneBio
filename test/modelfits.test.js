// Wave 3 slice D, B19: growth curves, enzyme kinetics and dose-response fits, with intervals. Expected values are worked in the test.
const test = require('node:test');
const assert = require('node:assert');
const K = require('../app/js/core/curves.js');
const rs = require('../app/js/core/repstats.js');
const M = require('../app/js/core/modelfits.js');
const near = (a, b, tol, msg) => assert.ok(Math.abs(a - b) <= tol, (msg || '') + ' ' + a + ' vs ' + b);

test('B19.1 the general fitter and its intervals agree with the textbook straight-line formulas', () => {
  // y = a + b x on x = 1..6; the standard errors are sqrt(s2 (1/n + xbar^2 / Sxx)) and sqrt(s2 / Sxx) with s2 = RSS / (n - 2)
  const xs = [1, 2, 3, 4, 5, 6], ys = [2.1, 3.9, 6.2, 7.8, 10.1, 12.2], n = 6, mx = 3.5, my = ys.reduce((a, b) => a + b) / n;
  const sxx = xs.reduce((a, x) => a + (x - mx) ** 2, 0), b = xs.reduce((a, x, i) => a + (x - mx) * (ys[i] - my), 0) / sxx, a = my - b * mx;
  const rss = ys.reduce((s, y, i) => s + (y - a - b * xs[i]) ** 2, 0), s2 = rss / (n - 2), seA = Math.sqrt(s2 * (1 / n + mx * mx / sxx)), seB = Math.sqrt(s2 / sxx);
  const r = K.nls((p, x) => p[0] + p[1] * x, [0, 1], xs.map((x, i) => ({ x, y: ys[i] })));
  near(r.p[0], a, 1e-7); near(r.p[1], b, 1e-7); near(r.se[0], seA, 1e-6); near(r.se[1], seB, 1e-6); assert.strictEqual(r.df, 4);
  const iv = K.intervals(r, 0.95), t = rs.tQuantile(0.975, 4);
  near(iv[1].lo, b - t * seB, 1e-6); near(iv[1].hi, b + t * seB, 1e-6); near(t, 2.7764451, 1e-5);
  assert.strictEqual(K.intervals(K.nls((p, x) => p[0] + p[1] * x, [0, 1], [{ x: 1, y: 1 }, { x: 2, y: 2 }]), 0.95), null, 'no degrees of freedom, no interval');
});
test('B19.2 a growth curve is fitted by the logistic or the Gompertz form; the rate, the lag, the plateau and the doubling time come out with intervals', () => {
  // exact data from y = ln(od/od0): the Zwietering logistic with A = 2, mu = 0.5, lambda = 3, offset so that the first reading is the zero of y
  const A = 2, mu = 0.5, lam = 3, y = t => A / (1 + Math.exp(4 * mu * (lam - t) / A + 2)), y0 = y(0), od0 = 0.05, pts = [];
  for (let t = 0; t <= 14; t += 0.5) pts.push({ t, od: od0 * Math.exp(y(t) - y0) });
  const f = M.fitGrowth(pts, { model: 'logistic' });
  near(f.params.mu, 0.5, 0.02); near(f.params.A, 2, 0.05); near(f.params.lambda, 3, 0.15); near(f.doublingTime, Math.LN2 / f.params.mu, 1e-12); near(f.plateauOd, od0 * Math.exp(f.params.A), 1e-12);
  assert.ok(f.r2 > 0.9999); assert.ok(f.intervals.mu.lo < f.params.mu && f.params.mu < f.intervals.mu.hi); assert.ok(f.doublingInterval.lo < f.doublingTime && f.doublingTime < f.doublingInterval.hi);
  assert.ok(f.notes.some(n => /first reading/.test(n)) && f.notes.some(n => /approximate/.test(n)));
  // Gompertz data fitted by the Gompertz form recovers its own parameters
  const g = t => 1.8 * Math.exp(-Math.exp(0.4 * Math.E * (2 - t) / 1.8 + 1)), gp = []; for (let t = 0; t <= 16; t += 0.5) gp.push({ t, od: 0.04 * Math.exp(g(t) - g(0)) });
  const gf = M.fitGrowth(gp, { model: 'gompertz' }); near(gf.params.mu, 0.4, 0.02); near(gf.params.A, 1.8, 0.05); near(gf.params.lambda, 2, 0.15);
  assert.ok(M.growthCurve(gf, 8) > M.growthCurve(gf, 1));
});
test('B19.3 the model-free rate is the steepest straight line through consecutive points of ln(OD): pure exponential growth gives its own rate', () => {
  // od = 0.01 exp(0.3 t): ln od is a line of slope 0.3, so every window gives 0.3 and the doubling time is ln 2 / 0.3 = 2.3105
  const pts = []; for (let t = 0; t <= 10; t++) pts.push({ t, od: 0.01 * Math.exp(0.3 * t) });
  const r = M.maxSlope(pts, { window: 4 }); near(r.mu, 0.3, 1e-12); near(r.doublingTime, Math.LN2 / 0.3, 1e-12); near(r.doublingTime, 2.3105, 1e-4); near(r.r2, 1, 1e-12);
  // a lag then growth: the steepest window sits in the growth part
  const lag = []; for (let t = 0; t <= 12; t++) lag.push({ t, od: t < 5 ? 0.02 : 0.02 * Math.exp(0.5 * (t - 5)) });
  const l = M.maxSlope(lag, { window: 4 }); near(l.mu, 0.5, 1e-12); assert.ok(l.from >= 5);
  assert.ok(M.maxSlope(pts.slice(0, 3), { window: 5 }).error);
  const withZero = M.maxSlope([{ t: 0, od: 0 }].concat(pts), { window: 4 }); assert.strictEqual(withZero.leftOut.length, 1); near(withZero.mu, 0.3, 1e-12);
});
test('B19.4 growth fits are refused when there is nothing to fit: too few readings, no rise, a plateau at or below zero', () => {
  assert.ok(M.fitGrowth([{ t: 0, od: 1 }, { t: 1, od: 2 }], {}).error);
  const flat = []; for (let t = 0; t < 8; t++) flat.push({ t, od: 0.1 }); assert.ok(M.fitGrowth(flat, {}).error);
  assert.ok(M.fitGrowth(flat, { model: 'richards' }).error);
  const bad = M.fitGrowth(flat.concat([{ t: 9, od: -1 }, { t: 10, od: NaN }]), {}); assert.ok(bad.error && bad.leftOut.length === 2);
});
test('B19.5 Michaelis-Menten: exact data give Vmax and Km with a zero-width interval; noisy data give an interval around the fit; kcat from the enzyme concentration', () => {
  const S = [0.5, 1, 2, 4, 8, 16], exact = S.map(s => ({ s, v: 10 * s / (2 + s) }));
  const f = M.fitMichaelisMenten(exact, { enzymeConc: 0.1 });
  near(f.params.Vmax, 10, 1e-6); near(f.params.Km, 2, 1e-6); near(f.kcat, 100, 1e-4); near(f.kcatOverKm, 50, 1e-4); near(M.michaelisMenten(f, 2), 5, 1e-6);
  const noise = [0.04, -0.05, 0.06, -0.04, 0.03, -0.02], noisy = S.map((s, i) => ({ s, v: 10 * s / (2 + s) + noise[i] }));
  const g = M.fitMichaelisMenten(noisy); assert.ok(g.intervals.Km.lo < g.params.Km && g.params.Km < g.intervals.Km.hi); near(g.params.Km, 2, 0.2); assert.ok(g.intervals.Vmax.hi - g.intervals.Vmax.lo > 0);
  assert.ok(g.warnings.some(w => /approximate/.test(w)));
  // the plateau is never reached: every concentration is far below Km
  const low = [0.1, 0.2, 0.3, 0.4, 0.5].map(s => ({ s, v: 10 * s / (50 + s) + (s === 0.3 ? 0.01 : 0) })); const lf = M.fitMichaelisMenten(low);
  if (!lf.error) assert.ok(lf.warnings.some(w => /plateau was never reached/.test(w)));
  assert.ok(M.fitMichaelisMenten([{ s: 1, v: 1 }, { s: 2, v: 1.5 }]).error); assert.ok(M.fitMichaelisMenten([{ s: 1, v: 1 }, { s: 1, v: 1.1 }, { s: 1, v: 0.9 }]).error);
});
test('B19.6 dose-response: the four-parameter fit gives the EC50 or IC50 at the midpoint, with an interval that stays above zero, and warns when it is extrapolated', () => {
  // a falling curve: 100 at zero dose, 5 at infinity, midpoint 5, slope 1.2 (an inhibitor)
  const doses = [0.01, 0.1, 1, 3, 10, 30, 100, 1000], curve = d => 5 + (100 - 5) / (1 + Math.pow(d / 5, 1.2));
  const r = M.fitDoseResponse(doses.map(d => ({ dose: d, response: curve(d) })), { kind: 'IC50' });
  near(r.ic50, 5, 1e-6); near(r.hill, 1.2, 1e-6); near(r.atZero, 100, 1e-5); near(r.atInfinity, 5, 1e-5); assert.strictEqual(r.direction, 'falling'); assert.strictEqual(r.kind, 'IC50');
  assert.ok(r.interval.lo > 0 && r.interval.lo <= 5 && r.interval.hi >= 5); assert.match(r.definition, /midpoint between the fitted plateaus/);
  const noise = [1.5, -2, 1, -1.5, 2, -1, 0.5, -0.5], n = M.fitDoseResponse(doses.map((d, i) => ({ dose: d, response: curve(d) + noise[i] })), { kind: 'IC50' });
  assert.ok(n.interval.lo < n.ic50 && n.ic50 < n.interval.hi && n.interval.lo > 0); near(n.ic50, 5, 1.5);
  // a rising curve called an IC50 is allowed but said to be unusual
  const up = M.fitDoseResponse(doses.map(d => ({ dose: d, response: 100 - curve(d) + 5 })), { kind: 'IC50' }); assert.ok(up.warnings.some(w => /unusual/.test(w)));
  // the midpoint (0.5) lies below the lowest dose tested (1): the fit says it is an extrapolation
  const edge = M.fitDoseResponse([1, 3, 10, 30, 100, 300].map(d => ({ dose: d, response: 5 + 95 / (1 + Math.pow(d / 0.5, 1)) })), { kind: 'EC50' });
  assert.ok(edge.error || edge.warnings.some(w => /outside the doses tested/.test(w)), JSON.stringify(edge.warnings || edge.error));
  assert.ok(M.fitDoseResponse([{ dose: 1, response: 1 }, { dose: 2, response: 2 }], {}).error);
  const withZero = M.fitDoseResponse(doses.map(d => ({ dose: d, response: curve(d) })).concat([{ dose: 0, response: 100 }]), {}); assert.strictEqual(withZero.leftOut.length, 1, 'a dose of zero is listed as left out'); near(withZero.ec50, 5, 1e-6);
});
