// @ts-check
// Standard curves for plate assays (Wave 2 slice C, B17): straight line, quadratic, and the four- and five-parameter logistic, with inverse prediction.
//
//   const K = CloneBio.curves;
//   K.fit(model, points)            model 'linear' | 'quadratic' | '4pl' | '5pl'; points [{ x, y }] -> { model, params, rss, r2, n, form, xRange, yRange, leftOut, converged } | { error }
//   K.predict(fit, x)               the curve's y at x
//   K.inverse(fit, y)               -> { x, outside, reason } the concentration that reads y
//   K.quantify({ model, standards, samples, blank })   blank subtraction, fit, and a concentration for each sample
//   K.nls(f, p0, points, opts)      any model y = f(p, x) by damped least squares -> { p, rss, df, sigma2, cov, se, converged } (Wave 3: growth, kinetics, dose-response)
//   K.intervals(nlsResult, level)   Wald t intervals of the parameters: p +/- t(1 - alpha/2, n - np) * se, se from sigma2 (J'J)^-1 (Bates and Watts 1988, ch. 2)
//
// Forms (x is the concentration, y the signal):
//   linear      y = a0 + a1 x
//   quadratic   y = a0 + a1 x + a2 x^2
//   4pl         y = d + (a - d) / (1 + (x / c)^b)          a: signal at zero, d: signal at infinity, c: the x at the midpoint, b: slope
//   5pl         y = d + (a - d) / (1 + (x / c)^b)^g        g: asymmetry (g = 1 is the four-parameter form)
// The five-parameter form is that of Gottschalk PW and Dunn JR (2005) The five-parameter logistic: a characterization and comparison with the
// four-parameter logistic. Anal Biochem 343:54-65. The four-parameter form is the one standard in immunoassay analysis. Both are fitted by damped
// least squares (Levenberg 1944, Marquardt 1963) from several starting points, with c and g kept positive by fitting their logarithms; the best
// residual wins. Points with x <= 0 cannot be on a logistic curve in x and are left out of those fits and listed. Fitting the log of x is not
// done: the residuals are in the signal, as the instrument measures it.
(/** @param {any} root @param {Function} factory */ function (root, factory) {
  const rs = (typeof module === 'object' && module.exports) ? require('./repstats.js') : root.CloneBio.repstats;
  const api = factory(rs);
  if (typeof module === 'object' && module.exports) module.exports = api;
  // @ts-ignore the UMD attach line builds the namespace object on first use
  else (root.CloneBio = root.CloneBio || {}).curves = api;
})(typeof self !== 'undefined' ? self : this, function (/** @type {any} */ rs) {
  'use strict';
  /** @type {any} */
  const K = {};
  const NPAR = { linear: 2, quadratic: 3, '4pl': 4, '5pl': 5 };
  K.MODELS = Object.keys(NPAR);
  K.FORMS = { linear: 'y = a0 + a1 x', quadratic: 'y = a0 + a1 x + a2 x^2', '4pl': 'y = d + (a - d) / (1 + (x / c)^b)', '5pl': 'y = d + (a - d) / (1 + (x / c)^b)^g' };

  /** solve A p = r by Gaussian elimination with partial pivoting; null when singular */
  function solve(/** @type {number[][]} */ A, /** @type {number[]} */ r) {
    const n = r.length, M = A.map((row, i) => row.concat([r[i]]));
    for (let c = 0; c < n; c++) {
      let p = c; for (let i = c + 1; i < n; i++) if (Math.abs(M[i][c]) > Math.abs(M[p][c])) p = i;
      if (Math.abs(M[p][c]) < 1e-300) return null;
      [M[c], M[p]] = [M[p], M[c]];
      for (let i = c + 1; i < n; i++) { const f = M[i][c] / M[c][c]; for (let j = c; j <= n; j++) M[i][j] -= f * M[c][j]; }
    }
    const out = new Array(n).fill(0);
    for (let i = n - 1; i >= 0; i--) { let s = M[i][n]; for (let j = i + 1; j < n; j++) s -= M[i][j] * out[j]; out[i] = s / M[i][i]; }
    return out;
  }

  /** the logistic curve for parameters [a, b, ln c, d, ln g] */
  function logistic(/** @type {number[]} */ p, /** @type {number} */ x, /** @type {boolean} */ five) {
    const a = p[0], b = p[1], c = Math.exp(p[2]), d = p[3], g = five ? Math.exp(p[4]) : 1;
    return d + (a - d) / Math.pow(1 + Math.pow(x / c, b), g);
  }
  function rssOf(/** @type {number[]} */ p, /** @type {{x:number,y:number}[]} */ pts, /** @type {boolean} */ five) {
    let s = 0; for (const q of pts) { const e = q.y - logistic(p, q.x, five); s += e * e; }
    return Number.isFinite(s) ? s : Infinity;
  }
  function lm(/** @type {number[]} */ p0, /** @type {{x:number,y:number}[]} */ pts, /** @type {boolean} */ five) {
    const np = five ? 5 : 4;
    let p = p0.slice(0, np), best = rssOf(p, pts, five), lambda = 1e-3;
    for (let it = 0; it < 600; it++) {
      const J = [], r = [];
      for (const q of pts) {
        const row = [], f0 = logistic(p, q.x, five);
        for (let k = 0; k < np; k++) { const h = 1e-6 * Math.max(1, Math.abs(p[k])), pp = p.slice(), pm = p.slice(); pp[k] += h; pm[k] -= h; row.push((logistic(pp, q.x, five) - logistic(pm, q.x, five)) / (2 * h)); }
        J.push(row); r.push(q.y - f0);
      }
      const JTJ = Array.from({ length: np }, (_, i) => Array.from({ length: np }, (_, j) => J.reduce((s, row) => s + row[i] * row[j], 0)));
      const JTr = Array.from({ length: np }, (_, i) => J.reduce((s, row, k) => s + row[i] * r[k], 0));
      let improved = false;
      for (let tries = 0; tries < 30; tries++) {
        const A = JTJ.map((row, i) => row.map((v, j) => v + (i === j ? lambda * Math.max(v, 1e-12) : 0))), step = solve(A, JTr);
        if (step) {
          const cand = p.map((v, i) => v + step[i]), s = rssOf(cand, pts, five);
          if (s < best) { const gain = best - s; p = cand; best = s; lambda = Math.max(lambda / 5, 1e-15); improved = true; if (gain < 1e-18 * (1 + best)) return { p, rss: best }; break; }
        }
        lambda *= 5;
      }
      if (!improved) break;
    }
    return { p, rss: best };
  }

  /** @param {string} model @param {{x:number,y:number}[]} points @returns {any} */
  K.fit = function (model, points) {
    if (!(model in NPAR)) return { error: 'The model is one of ' + K.MODELS.join(', ') + '.' };
    const logisticModel = model === '4pl' || model === '5pl';
    const leftOut = [], pts = [];
    (points || []).forEach((q, i) => {
      if (!q || !Number.isFinite(q.x) || !Number.isFinite(q.y)) leftOut.push({ index: i, why: 'not a number' });
      else if (logisticModel && !(q.x > 0)) leftOut.push({ index: i, why: 'x must be above zero for a logistic curve' });
      else pts.push({ x: q.x, y: q.y });
    });
    const need = NPAR[model] + 1;
    if (pts.length < need) return { error: 'A ' + model + ' fit has ' + NPAR[model] + ' parameters and needs at least ' + need + ' usable points; there are ' + pts.length + '.', leftOut };
    if (new Set(pts.map(q => q.x)).size < NPAR[model]) return { error: 'A ' + model + ' fit needs at least ' + NPAR[model] + ' different concentrations.', leftOut };
    const xs = pts.map(q => q.x), ys = pts.map(q => q.y), n = pts.length;
    const xRange = [Math.min(...xs), Math.max(...xs)], yRange = [Math.min(...ys), Math.max(...ys)];
    const ymean = ys.reduce((a, b) => a + b, 0) / n, sst = ys.reduce((a, b) => a + (b - ymean) * (b - ymean), 0);
    /** @type {any} */ let params, rss, converged = true;
    if (!logisticModel) {
      const deg = NPAR[model] - 1;
      const A = Array.from({ length: deg + 1 }, (_, i) => Array.from({ length: deg + 1 }, (_, j) => xs.reduce((s, x) => s + Math.pow(x, i + j), 0)));
      const r = Array.from({ length: deg + 1 }, (_, i) => pts.reduce((s, q) => s + q.y * Math.pow(q.x, i), 0));
      const c = solve(A, r);
      if (!c) return { error: 'The standards do not determine this curve (the points are degenerate).', leftOut };
      params = { a0: c[0], a1: c[1] }; if (deg === 2) params.a2 = c[2];
      rss = pts.reduce((s, q) => { const e = q.y - (c[0] + c[1] * q.x + (deg === 2 ? c[2] * q.x * q.x : 0)); return s + e * e; }, 0);
    } else {
      const five = model === '5pl', sorted = pts.slice().sort((p, q) => p.x - q.x), lo = sorted[0].y, hi = sorted[sorted.length - 1].y, span = (yRange[1] - yRange[0]) || 1;
      const mid = (lo + hi) / 2; let cx = Math.sqrt(xRange[0] * xRange[1]), bestd = Infinity;
      for (const q of sorted) { const d = Math.abs(q.y - mid); if (d < bestd) { bestd = d; cx = q.x; } }
      let best = null;
      const starts = [];
      for (const b of [1, 2, 0.5, 4, 1.5]) for (const c of [cx, Math.sqrt(xRange[0] * xRange[1]), cx * 3, cx / 3]) for (const ext of [0, 0.1, 0.3]) {
        const dir = hi >= lo ? 1 : -1;
        starts.push([lo - dir * ext * span, b, Math.log(c), hi + dir * ext * span, 0]);
      }
      for (const s of starts) {
        const r = lm(s, pts, five);
        if (!best || r.rss < best.rss) best = r;
        if (best.rss <= 1e-24 * (1 + sst)) break;
      }
      if (!best || !Number.isFinite(best.rss)) return { error: 'The fit did not converge: the standards may not follow an S-shaped curve.', leftOut };
      const q = best.p;
      params = { a: q[0], b: q[1], c: Math.exp(q[2]), d: q[3] }; if (five) params.g = Math.exp(q[4]);
      rss = best.rss;
      if (!(best.rss < 0.5 * sst || sst === 0)) converged = false;
    }
    const fit = { model, params, rss, r2: sst > 0 ? 1 - rss / sst : 1, n, form: K.FORMS[model], xRange, yRange, leftOut, converged, status: converged ? 'ok' : 'poor fit: the curve explains little of the spread' };
    return fit;
  };


  /**
   * A general damped least-squares fit (Levenberg 1944, Marquardt 1963) with a numerical Jacobian. f(p, x) is the model; p0 the start.
   * The covariance of the parameters is sigma2 (J'J)^-1 with sigma2 = rss / (n - np), the usual linearised estimate (Bates and Watts 1988); it is an
   * approximation that is poor for few points or strongly curved models, and the callers say so.
   * @param {(p: number[], x: number) => number} f @param {number[]} p0 @param {{x:number,y:number}[]} pts @param {any} [opts] @returns {any}
   */
  K.nls = function (f, p0, pts, opts) {
    const np = p0.length, n = pts.length, maxIter = (opts && opts.maxIter) || 400;
    const rssOfP = (/** @type {number[]} */ p) => { let s = 0; for (const q of pts) { const e = q.y - f(p, q.x); s += e * e; } return Number.isFinite(s) ? s : Infinity; };
    let p = p0.slice(), best = rssOfP(p), lambda = 1e-3, iterations = 0;
    const jac = (/** @type {number[]} */ pp) => pts.map(q => { const row = []; for (let k = 0; k < np; k++) { const h = 1e-6 * Math.max(1, Math.abs(pp[k])), a = pp.slice(), b = pp.slice(); a[k] += h; b[k] -= h; row.push((f(a, q.x) - f(b, q.x)) / (2 * h)); } return row; });
    for (; iterations < maxIter; iterations++) {
      const J = jac(p), r = pts.map(q => q.y - f(p, q.x));
      const JTJ = Array.from({ length: np }, (_, i) => Array.from({ length: np }, (_, j) => J.reduce((s, row) => s + row[i] * row[j], 0)));
      const JTr = Array.from({ length: np }, (_, i) => J.reduce((s, row, k) => s + row[i] * r[k], 0));
      let improved = false, done = false;
      for (let tries = 0; tries < 30; tries++) {
        const A = JTJ.map((row, i) => row.map((v, j) => v + (i === j ? lambda * Math.max(v, 1e-12) : 0))), step = solve(A, JTr);
        if (step) { const cand = p.map((v, i) => v + step[i]), s = rssOfP(cand); if (s < best) { const gain = best - s; p = cand; best = s; lambda = Math.max(lambda / 5, 1e-15); improved = true; if (gain < 1e-18 * (1 + best)) done = true; break; } }
        lambda *= 5;
      }
      if (!improved || done) break;
    }
    const df = n - np, sigma2 = df > 0 ? best / df : null;
    const J = jac(p), JTJ = Array.from({ length: np }, (_, i) => Array.from({ length: np }, (_, j) => J.reduce((s, row) => s + row[i] * row[j], 0)));
    /** @type {number[][]|null} */ let cov = null;
    if (sigma2 !== null) {
      const cols = Array.from({ length: np }, (_, k) => solve(JTJ, Array.from({ length: np }, (_, i) => (i === k ? 1 : 0))));
      if (cols.every(c => c)) cov = Array.from({ length: np }, (_, i) => Array.from({ length: np }, (_, j) => /** @type {number[]} */ (cols[j])[i] * sigma2));
    }
    const se = cov ? cov.map((row, i) => Math.sqrt(Math.max(row[i], 0))) : null;
    return { p, rss: best, n, df, sigma2, cov, se, iterations, converged: Number.isFinite(best) };
  };
  K.intervals = function (/** @type {any} */ r, /** @type {number} */ level) {
    if (!r.se || r.df <= 0) return null;
    const lv = level || 0.95, t = rs.tQuantile(1 - (1 - lv) / 2, r.df);
    return r.p.map((/** @type {number} */ v, /** @type {number} */ i) => ({ lo: v - t * r.se[i], hi: v + t * r.se[i], se: r.se[i], level: lv, df: r.df }));
  };

  K.predict = function (/** @type {any} */ fit, /** @type {number} */ x) {
    const p = fit.params;
    if (fit.model === 'linear') return p.a0 + p.a1 * x;
    if (fit.model === 'quadratic') return p.a0 + p.a1 * x + p.a2 * x * x;
    return logistic([p.a, p.b, Math.log(p.c), p.d, p.g === undefined ? 0 : Math.log(p.g)], x, fit.model === '5pl');
  };

  /** @returns {{ x: number|null, outside: boolean, reason: string|null, ambiguous?: boolean }} */
  K.inverse = function (/** @type {any} */ fit, /** @type {number} */ y) {
    const p = fit.params, yr = fit.yRange, outsideStd = y < yr[0] || y > yr[1];
    if (!Number.isFinite(y)) return { x: null, outside: true, reason: 'The signal is not a number.' };
    if (fit.model === 'linear') {
      if (p.a1 === 0) return { x: null, outside: true, reason: 'The line is flat, so no concentration can be read from it.' };
      return { x: (y - p.a0) / p.a1, outside: outsideStd, reason: outsideStd ? 'The signal is outside the standards, so this is an extrapolation.' : null };
    }
    if (fit.model === 'quadratic') {
      const { a0, a1, a2 } = p;
      if (a2 === 0) return a1 === 0 ? { x: null, outside: true, reason: 'The curve is flat.' } : { x: (y - a0) / a1, outside: outsideStd, reason: null };
      const disc = a1 * a1 - 4 * a2 * (a0 - y);
      if (disc < 0) return { x: null, outside: true, reason: 'The signal is beyond the top or bottom of the curve.' };
      const s = Math.sqrt(disc), roots = [(-a1 + s) / (2 * a2), (-a1 - s) / (2 * a2)], inside = roots.filter(r => r >= fit.xRange[0] - 1e-12 && r <= fit.xRange[1] + 1e-12);
      if (inside.length === 0) return { x: null, outside: true, reason: 'No concentration inside the standards reads this signal.' };
      return { x: inside[0], outside: outsideStd, reason: null, ambiguous: inside.length > 1 };
    }
    const { a, b, c, d } = p, g = p.g === undefined ? 1 : p.g, r = (a - d) / (y - d);
    if (!(r > 1)) return { x: null, outside: true, reason: 'The signal is at or beyond the curve\'s asymptote (' + (y === d ? 'top' : 'beyond the asymptotes') + '), so no concentration can be read.' };
    const x = c * Math.pow(Math.pow(r, 1 / g) - 1, 1 / b);
    return { x: Number.isFinite(x) ? x : null, outside: outsideStd, reason: outsideStd ? 'The signal is outside the standards, so this is an extrapolation.' : null };
  };

  /**
   * standards: [{ conc, signal }] (repeat a concentration for replicates); samples: [{ name, values: [signals], dilution? }]; blank: [signals] or a number.
   * @param {any} o @returns {any}
   */
  K.quantify = function (o) {
    o = o || {};
    const notes = [], blankVals = Array.isArray(o.blank) ? o.blank : (typeof o.blank === 'number' ? [o.blank] : []);
    const blank = blankVals.length ? rs.summarise(blankVals).mean : 0;
    notes.push(blankVals.length ? 'The blank (mean of ' + blankVals.length + ' well' + (blankVals.length === 1 ? '' : 's') + ', ' + blank + ') was subtracted from every standard and sample.' : 'No blank was given, so nothing was subtracted.');
    const std = (o.standards || []).map((/** @type {any} */ s) => ({ x: Number(s.conc), y: Number(s.signal) - blank }));
    const fit = K.fit(o.model, std);
    if (fit.error) return { error: fit.error, notes };
    const rows = (o.samples || []).map((/** @type {any} */ s) => {
      const vals = (s.values || []).map(Number).filter(Number.isFinite).map((/** @type {number} */ v) => v - blank);
      const sm = rs.summarise(vals), inv = sm.mean === null ? { x: null, outside: true, reason: 'No signal.' } : K.inverse(fit, sm.mean);
      const per = vals.map((/** @type {number} */ v) => K.inverse(fit, v).x);
      const concs = per.filter((/** @type {any} */ v) => v !== null);
      const spread = concs.length >= 2 ? rs.summarise(concs) : null;
      const dil = s.dilution === undefined ? null : Number(s.dilution);
      return { name: s.name, n: vals.length, signalMean: sm.mean, concentration: inv.x, outside: inv.outside, reason: inv.reason, perReplicate: per, concSd: spread ? spread.sd : null, dilution: dil, corrected: inv.x !== null && dil && dil > 0 ? inv.x * dil : null };
    });
    return { fit, blank, rows, notes };
  };
  return K;
});
