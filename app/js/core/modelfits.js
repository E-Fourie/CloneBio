// @ts-check
// Growth curves, enzyme kinetics and dose-response fits (Wave 3 slice D, B19). Pure functions on top of the least-squares fitter in curves.js.
//
//   const M = CloneBio.modelfits;
//   M.fitGrowth(points, { model })       points [{ t, od }]; model 'logistic' | 'gompertz' -> { model, params: { A, mu, lambda }, intervals, doublingTime, ... } | { error }
//   M.maxSlope(points, { window })       model-free: the steepest straight line through `window` consecutive points of ln(od) -> { mu, doublingTime, r2, from, to }
//   M.fitMichaelisMenten(points, { enzymeConc })   points [{ s, v }] -> { params: { Vmax, Km }, intervals, kcat, warnings, ... } | { error }
//   M.fitDoseResponse(points, { kind })  points [{ dose, response }]; kind 'EC50' | 'IC50' -> { ec50, interval, hill, atZero, atInfinity, direction, warnings, fit } | { error }
//
// Growth. The curve is fitted to y = ln(od / od0), od0 being the first reading (so the first y is 0; stated in the result), with the two forms of
// Zwietering MH, Jongenburger I, Rombouts FM, van 't Riet K (1990) Modeling of the bacterial growth curve. Appl Environ Microbiol 56:1875-1881:
//   logistic   y = A / (1 + exp(4 mu (lambda - t) / A + 2))
//   Gompertz   y = A exp(-exp(mu e (lambda - t) / A + 1))
// A is the rise of ln(od) from start to plateau, mu the maximum specific growth rate (per unit of t) and lambda the lag. Doubling time is ln 2 / mu.
// Michaelis-Menten: v = Vmax s / (Km + s) (Michaelis and Menten 1913), fitted by non-linear least squares in v (not by a straight-line transform).
// Dose-response: the four-parameter logistic of curves.js; the EC50 or IC50 reported is the dose at the midpoint between the fitted plateaus (the "relative"
// value), found as the parameter c, with an interval from the standard error of ln c (so it stays above zero).
// Intervals are Wald t intervals from the linearised covariance (curves.js K.intervals): approximate, and poor for few points. Every result says so.
(/** @param {any} root @param {Function} factory */ function (root, factory) {
  const load = (/** @type {string} */ n) => ((typeof module === 'object' && module.exports) ? require('./' + n + '.js') : root.CloneBio[n]);
  const api = factory(load('curves'), load('repstats'));
  if (typeof module === 'object' && module.exports) module.exports = api;
  // @ts-ignore the UMD attach line builds the namespace object on first use
  else (root.CloneBio = root.CloneBio || {}).modelfits = api;
})(typeof self !== 'undefined' ? self : this, function (/** @type {any} */ K, /** @type {any} */ rs) {
  'use strict';
  /** @type {any} */
  const M = {};
  const E = Math.E, LN2 = Math.LN2;
  M.INTERVAL_NOTE = 'Intervals are approximate (linearised, from the fit\'s own residuals) and are wide or unreliable with few points.';
  M.GROWTH_FORMS = { logistic: 'y = A / (1 + exp(4 mu (lambda - t) / A + 2))', gompertz: 'y = A exp(-exp(mu e (lambda - t) / A + 1))' };

  const finite = (/** @type {any} */ v) => typeof v === 'number' && Number.isFinite(v);
  function line(/** @type {number[]} */ xs, /** @type {number[]} */ ys) {
    const n = xs.length, mx = xs.reduce((a, b) => a + b, 0) / n, my = ys.reduce((a, b) => a + b, 0) / n;
    let sxx = 0, sxy = 0, syy = 0; for (let i = 0; i < n; i++) { sxx += (xs[i] - mx) ** 2; sxy += (xs[i] - mx) * (ys[i] - my); syy += (ys[i] - my) ** 2; }
    const slope = sxx > 0 ? sxy / sxx : 0;
    return { slope, intercept: my - slope * mx, r2: syy > 0 ? (sxy * sxy) / (sxx * syy) : 1 };
  }

  /** @returns {any} */
  M.maxSlope = function (/** @type {{t:number,od:number}[]} */ points, /** @type {any} */ opts) {
    const w = Math.max(3, Math.floor((opts && opts.window) || 5)), left = [], pts = [];
    (points || []).forEach((q, i) => { if (!q || !finite(q.t) || !finite(q.od)) left.push({ index: i, why: 'not a number' }); else if (!(q.od > 0)) left.push({ index: i, why: 'a reading of zero or below has no logarithm' }); else pts.push({ t: q.t, y: Math.log(q.od) }); });
    pts.sort((a, b) => a.t - b.t);
    if (pts.length < w) return { error: 'The window is ' + w + ' points and there are ' + pts.length + ' usable readings.', leftOut: left };
    let best = null;
    for (let i = 0; i + w <= pts.length; i++) {
      const seg = pts.slice(i, i + w), l = line(seg.map(q => q.t), seg.map(q => q.y));
      if (!best || l.slope > best.mu) best = { mu: l.slope, r2: l.r2, from: seg[0].t, to: seg[w - 1].t, intercept: l.intercept };
    }
    if (!best || !(best.mu > 0)) return { error: 'No stretch of the curve rises, so no growth rate can be read.', leftOut: left };
    return Object.assign(best, { doublingTime: LN2 / best.mu, window: w, leftOut: left, note: 'The steepest straight line through ' + w + ' consecutive points of ln(OD); the window is a setting, not a measured value.' });
  };

  const growthFn = (/** @type {string} */ model) => (/** @type {number[]} */ p, /** @type {number} */ t) => {
    const A = p[0], mu = p[1], lam = p[2];
    return model === 'logistic' ? A / (1 + Math.exp(4 * mu * (lam - t) / A + 2)) : A * Math.exp(-Math.exp(mu * E * (lam - t) / A + 1));
  };
  /** @returns {any} */
  M.fitGrowth = function (/** @type {{t:number,od:number}[]} */ points, /** @type {any} */ opts) {
    const model = (opts && opts.model) || 'logistic';
    if (model !== 'logistic' && model !== 'gompertz') return { error: 'The growth model is logistic or gompertz.' };
    const left = [], raw = [];
    (points || []).forEach((q, i) => { if (!q || !finite(q.t) || !finite(q.od)) left.push({ index: i, why: 'not a number' }); else if (!(q.od > 0)) left.push({ index: i, why: 'a reading of zero or below has no logarithm' }); else raw.push({ t: q.t, od: q.od }); });
    raw.sort((a, b) => a.t - b.t);
    if (raw.length < 5) return { error: 'A growth fit has 3 parameters and needs at least 5 usable readings; there are ' + raw.length + '.', leftOut: left };
    const od0 = raw[0].od, pts = raw.map(q => ({ x: q.t, y: Math.log(q.od / od0) }));
    const A0 = Math.max(...pts.map(q => q.y));
    if (!(A0 > 0)) return { error: 'The readings never rise above the first one, so there is no growth to fit.', leftOut: left };
    const ms = M.maxSlope(raw, { window: Math.min(5, raw.length) });
    const mu0 = ms.error ? A0 / (pts[pts.length - 1].x - pts[0].x || 1) : ms.mu;
    const tm = ms.error ? pts[0].x : (ms.from + ms.to) / 2, ym = ms.error ? 0 : ms.intercept + ms.mu * tm - Math.log(od0);
    const lam0 = tm - ym / mu0, f = growthFn(model);
    let best = null;
    for (const a of [1, 0.8, 1.2]) for (const m of [1, 0.5, 2]) for (const l of [0, 0.3 * (pts[pts.length - 1].x - pts[0].x)]) {
      const r = K.nls(f, [A0 * a, mu0 * m, lam0 + l], pts);
      if (!best || r.rss < best.rss) best = r;
    }
    if (!best || !Number.isFinite(best.rss)) return { error: 'The fit did not converge.', leftOut: left };
    const ints = K.intervals(best, 0.95), [A, mu, lambda] = best.p, ok = A > 0 && mu > 0;
    if (!ok) return { error: 'The fit gave a plateau or a rate at or below zero, so it is not a growth curve.', leftOut: left };
    const ym2 = pts.reduce((a, q) => a + q.y, 0) / pts.length, sst = pts.reduce((a, q) => a + (q.y - ym2) ** 2, 0);
    return {
      model, form: M.GROWTH_FORMS[model], params: { A, mu, lambda }, intervals: ints ? { A: ints[0], mu: ints[1], lambda: ints[2] } : null,
      doublingTime: LN2 / mu, doublingInterval: ints && ints[1].lo > 0 ? { lo: LN2 / ints[1].hi, hi: LN2 / ints[1].lo } : null,
      plateauOd: od0 * Math.exp(A), od0, rss: best.rss, r2: sst > 0 ? 1 - best.rss / sst : 1, n: pts.length, leftOut: left,
      notes: ['Fitted to ln(OD / ' + od0 + '), where ' + od0 + ' is the first reading.', M.INTERVAL_NOTE, 'Growth is in the units of t: mu is per that unit and the doubling time is in it.']
    };
  };
  M.growthCurve = function (/** @type {any} */ fit, /** @type {number} */ t) { return fit.od0 * Math.exp(growthFn(fit.model)([fit.params.A, fit.params.mu, fit.params.lambda], t)); };

  /** @returns {any} */
  M.fitMichaelisMenten = function (/** @type {{s:number,v:number}[]} */ points, /** @type {any} */ opts) {
    const left = [], pts = [];
    (points || []).forEach((q, i) => { if (!q || !finite(q.s) || !finite(q.v)) left.push({ index: i, why: 'not a number' }); else if (q.s < 0) left.push({ index: i, why: 'a negative concentration' }); else pts.push({ x: q.s, y: q.v }); });
    if (pts.length < 3) return { error: 'A Michaelis-Menten fit has 2 parameters and needs at least 3 usable points; there are ' + pts.length + '.', leftOut: left };
    if (new Set(pts.map(q => q.x)).size < 3) return { error: 'The fit needs at least 3 different substrate concentrations.', leftOut: left };
    const vmaxStart = Math.max(...pts.map(q => q.y)) * 1.2 || 1, sorted = pts.map(q => q.x).sort((a, b) => a - b), kmStart = sorted[Math.floor(sorted.length / 2)] || 1;
    const hw = pts.filter(q => q.x > 0 && q.y > 0), starts = [[vmaxStart, kmStart], [vmaxStart * 2, kmStart * 3], [vmaxStart / 2, kmStart / 3]];
    if (hw.length >= 2) { const l = line(hw.map(q => q.x), hw.map(q => q.x / q.y)); if (l.slope > 0 && l.intercept > 0) starts.unshift([1 / l.slope, l.intercept / l.slope]); }
    const f = (/** @type {number[]} */ p, /** @type {number} */ s) => p[0] * s / (p[1] + s);
    let best = null; for (const s0 of starts) { const r = K.nls(f, s0, pts); if (!best || r.rss < best.rss) best = r; }
    if (!best || !Number.isFinite(best.rss) || !(best.p[0] > 0) || !(best.p[1] > 0)) return { error: 'The fit did not give a positive Vmax and Km; the points may not follow a saturating curve.', leftOut: left };
    const ints = K.intervals(best, 0.95), [Vmax, Km] = best.p, warnings = [M.INTERVAL_NOTE];
    const top = Math.max(...pts.map(q => q.x));
    if (top < Km) warnings.push('The highest substrate concentration (' + top + ') is below the fitted Km, so the plateau was never reached and Vmax is an extrapolation.');
    if (Math.min(...pts.map(q => q.x)) > Km) warnings.push('The lowest substrate concentration is above the fitted Km, so Km is an extrapolation.');
    const e = opts && opts.enzymeConc, kcat = finite(e) && e > 0 ? Vmax / e : null;
    return { form: 'v = Vmax s / (Km + s)', params: { Vmax, Km }, intervals: ints ? { Vmax: ints[0], Km: ints[1] } : null, kcat, kcatOverKm: kcat !== null ? kcat / Km : null, rss: best.rss, n: pts.length, leftOut: left, warnings };
  };
  M.michaelisMenten = function (/** @type {any} */ fit, /** @type {number} */ s) { return fit.params.Vmax * s / (fit.params.Km + s); };

  /** @returns {any} */
  M.fitDoseResponse = function (/** @type {{dose:number,response:number}[]} */ points, /** @type {any} */ opts) {
    const kind = (opts && opts.kind) === 'IC50' ? 'IC50' : 'EC50';
    const fit = K.fit('4pl', (points || []).map(q => ({ x: q && q.dose, y: q && q.response })));
    if (fit.error) return { error: fit.error, leftOut: fit.leftOut };
    const pts = (points || []).filter(q => q && finite(q.dose) && q.dose > 0 && finite(q.response)).map(q => ({ x: q.dose, y: q.response }));
    const f = (/** @type {number[]} */ p, /** @type {number} */ x) => K.predict({ model: '4pl', params: { a: p[0], b: p[1], c: Math.exp(p[2]), d: p[3] } }, x);
    const r = K.nls(f, [fit.params.a, fit.params.b, Math.log(fit.params.c), fit.params.d], pts), ints = K.intervals(r, 0.95);
    const { a, b, c, d } = fit.params, warnings = [M.INTERVAL_NOTE];
    const interval = ints ? { lo: Math.exp(ints[2].lo), hi: Math.exp(ints[2].hi), level: 0.95, df: ints[2].df } : null;
    if (c < fit.xRange[0] || c > fit.xRange[1]) warnings.push('The fitted midpoint (' + c + ') is outside the doses tested (' + fit.xRange[0] + ' to ' + fit.xRange[1] + '), so it is an extrapolation.');
    if (!fit.converged) warnings.push(fit.status);
    if (Math.abs(b) < 0.3 || Math.abs(b) > 10) warnings.push('The slope (' + b + ') is very shallow or very steep; check the fit by eye.');
    const direction = a < d ? 'rising' : 'falling';
    if ((kind === 'IC50' && direction === 'rising') || (kind === 'EC50' && direction === 'falling')) warnings.push('The curve is ' + direction + ', which is unusual for an ' + kind + '; the value is still the midpoint between the plateaus.');
    return {
      kind, [kind === 'IC50' ? 'ic50' : 'ec50']: c, ec50: c, interval, hill: b, atZero: a, atInfinity: d, direction, rss: r.rss, r2: fit.r2, n: fit.n, leftOut: fit.leftOut, fit, warnings,
      definition: 'The ' + kind + ' here is the dose at the midpoint between the fitted plateaus (a relative value), not the dose that gives half of a separate control.'
    };
  };
  void rs;
  return M;
});
