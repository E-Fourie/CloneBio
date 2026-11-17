// @ts-check
// Replicate statistics with a biological-versus-technical question (Wave 2 slice C, B5). Pure functions.
//
//   const R = CloneBio.repstats;
//   R.summarise(values, { level })            -> { n, mean, sd, sem, cv, ci: { lo, hi, level, df, t } | null, leftOut: [], reason }
//   R.tQuantile(p, df)                        the p quantile of Student's t distribution
//   R.tCdf(t, df)
//   R.replicates(groups, { kind, level })     -> { needsKind, prompt } until the caller says biological or technical; then one summary per group
//   R.compare(a, b)                           Welch's two-sample t test -> { t, df, p, meanDiff, ... }
//
// Student's t distribution function is the regularised incomplete beta function: for t > 0, F(t) = 1 - I_x(df/2, 1/2) / 2 with x = df / (df + t^2).
// The incomplete beta is evaluated by the continued fraction of Lentz's method (the classical split at x < (a + 1) / (a + b + 2)). Quantiles are found
// by bisection on the distribution function, so nothing here is a table lookup. Welch's test: Welch (1947), Biometrika 34:28-35, with the
// Satterthwaite degrees of freedom. A confidence interval of a mean: mean +/- t(1 - alpha/2, n - 1) * SEM (standard; any statistics text).
// The statistics assume independent replicates; the prompt in replicates() exists because technical repeats of one sample are not independent.
(/** @param {any} root @param {Function} factory */ function (root, factory) {
  const cs = (typeof module === 'object' && module.exports) ? require('./cellstats.js') : root.CloneBio.cellstats;
  const api = factory(cs);
  if (typeof module === 'object' && module.exports) module.exports = api;
  // @ts-ignore the UMD attach line builds the namespace object on first use
  else (root.CloneBio = root.CloneBio || {}).repstats = api;
})(typeof self !== 'undefined' ? self : this, function (/** @type {any} */ cs) {
  'use strict';
  /** @type {any} */
  const R = {};
  const lnGamma = cs.lnGamma;

  function betacf(/** @type {number} */ a, /** @type {number} */ b, /** @type {number} */ x) {
    const tiny = 1e-300; let c = 1, d = 1 - (a + b) * x / (a + 1);
    if (Math.abs(d) < tiny) d = tiny;
    d = 1 / d; let h = d;
    for (let m = 1; m <= 500; m++) {
      const m2 = 2 * m;
      let aa = m * (b - m) * x / ((a + m2 - 1) * (a + m2));
      d = 1 + aa * d; if (Math.abs(d) < tiny) d = tiny; c = 1 + aa / c; if (Math.abs(c) < tiny) c = tiny; d = 1 / d; h *= d * c;
      aa = -(a + m) * (a + b + m) * x / ((a + m2) * (a + m2 + 1));
      d = 1 + aa * d; if (Math.abs(d) < tiny) d = tiny; c = 1 + aa / c; if (Math.abs(c) < tiny) c = tiny; d = 1 / d;
      const del = d * c; h *= del;
      if (Math.abs(del - 1) < 1e-15) break;
    }
    return h;
  }
  /** regularised incomplete beta I_x(a, b) */
  function betai(/** @type {number} */ a, /** @type {number} */ b, /** @type {number} */ x) {
    if (x <= 0) return 0; if (x >= 1) return 1;
    const bt = Math.exp(lnGamma(a + b) - lnGamma(a) - lnGamma(b) + a * Math.log(x) + b * Math.log(1 - x));
    return x < (a + 1) / (a + b + 2) ? bt * betacf(a, b, x) / a : 1 - bt * betacf(b, a, 1 - x) / b;
  }
  R._betai = betai;

  R.tCdf = function (/** @type {number} */ t, /** @type {number} */ df) {
    if (!(df > 0)) throw new Error('Degrees of freedom must be positive.');
    if (t === 0) return 0.5;
    const tail = 0.5 * betai(df / 2, 0.5, df / (df + t * t));
    return t > 0 ? 1 - tail : tail;
  };
  /** @param {number} p @param {number} df @returns {number} */
  R.tQuantile = function (p, df) {
    if (!(p > 0 && p < 1)) throw new Error('A quantile needs a probability between 0 and 1.');
    if (p === 0.5) return 0;
    if (p < 0.5) return -R.tQuantile(1 - p, df);
    let lo = 0, hi = 1;
    while (R.tCdf(hi, df) < p) { hi *= 2; if (hi > 1e12) break; }
    for (let i = 0; i < 200; i++) { const mid = (lo + hi) / 2; if (R.tCdf(mid, df) < p) lo = mid; else hi = mid; }
    return (lo + hi) / 2;
  };

  const usable = (/** @type {any} */ v) => typeof v === 'number' && Number.isFinite(v);
  /** @param {any} values @param {{ level?: number }} [o] @returns {any} */
  R.summarise = function (values, o) {
    const level = o && o.level !== undefined ? o.level : 0.95;
    if (!(level > 0 && level < 1)) throw new Error('The confidence level is between 0 and 1.');
    const list = Array.isArray(values) ? values : [], /** @type {number[]} */ x = [], leftOut = [];
    list.forEach((v, i) => { const n = typeof v === 'string' && v.trim() !== '' ? Number(v) : v; if (usable(n)) x.push(n); else leftOut.push({ index: i, value: v }); });
    const n = x.length;
    if (n === 0) return { n, mean: null, sd: null, sem: null, cv: null, ci: null, leftOut, reason: 'There are no usable values.' };
    const m = x.reduce((a, b) => a + b, 0) / n;
    if (n < 2) return { n, mean: m, sd: null, sem: null, cv: null, ci: null, leftOut, reason: 'One value gives no spread: the SD, SEM and interval need at least two.' };
    const ss = x.reduce((a, b) => a + (b - m) * (b - m), 0), sd = Math.sqrt(ss / (n - 1)), sem = sd / Math.sqrt(n);
    const t = R.tQuantile(1 - (1 - level) / 2, n - 1);
    return { n, mean: m, sd, sem, cv: m === 0 ? null : sd / Math.abs(m), ci: { lo: m - t * sem, hi: m + t * sem, level, df: n - 1, t }, leftOut, reason: null };
  };

  R.PROMPT = 'Are these replicates biological (separate animals, cultures or preparations, each one independent) or technical (the same sample measured again)? The statistics, and what n means, depend on the answer.';
  /** @param {any[]} groups @param {{ kind?: string, level?: number }} [o] @returns {any} */
  R.replicates = function (groups, o) {
    const kind = o && o.kind, level = o && o.level;
    if (kind !== 'biological' && kind !== 'technical') return { needsKind: true, prompt: R.PROMPT, groups: null };
    /** @type {any[]} */ const out = [], warnings = [];
    for (const g of groups || []) {
      if (g && Array.isArray(g.units)) {
        if (kind === 'technical') {
          const all = [].concat(...g.units.map((/** @type {any} */ u) => u.values || []));
          out.push(Object.assign({ name: g.name, nIs: 'technical values' }, R.summarise(all, { level })));
          continue;
        }
        const means = g.units.map((/** @type {any} */ u) => R.summarise(u.values || [], { level }).mean).filter(usable);
        out.push(Object.assign({ name: g.name, nIs: 'biological units (technical values within each were averaged first)', unitMeans: means }, R.summarise(means, { level })));
      } else {
        out.push(Object.assign({ name: g && g.name, nIs: kind === 'biological' ? 'biological units' : 'technical values' }, R.summarise(g && g.values, { level })));
      }
    }
    if (kind === 'technical') warnings.push('Technical replicates describe the measurement, not the experiment. An interval from them must not be read as an interval for a biological effect.');
    if (out.some(g => g.leftOut && g.leftOut.length)) warnings.push('Some values were not numbers and were left out, not changed to zero.');
    return { needsKind: false, kind, groups: out, warnings };
  };

  /** Welch's t test of two samples (not assumed to have equal variances). @returns {any} */
  R.compare = function (/** @type {any[]} */ a, /** @type {any[]} */ b) {
    const A = R.summarise(a), B = R.summarise(b);
    if (A.n < 2 || B.n < 2) return { error: 'Each side needs at least two values.' };
    const va = A.sd * A.sd / A.n, vb = B.sd * B.sd / B.n, se = Math.sqrt(va + vb);
    if (se === 0) return { error: 'Both samples have no spread, so the test is not defined.' };
    const t = (A.mean - B.mean) / se, df = (va + vb) * (va + vb) / (va * va / (A.n - 1) + vb * vb / (B.n - 1));
    const p = 2 * (1 - R.tCdf(Math.abs(t), df));
    return { t, df, p: Math.min(1, p), meanDiff: A.mean - B.mean, a: A, b: B, note: 'The test is only as sound as the independence of the replicates: technical repeats of one sample do not count as separate samples.' };
  };
  return R;
});
