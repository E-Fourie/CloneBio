// Counting statistics for the Cell Counter (spec W1-06, B11): an exact interval on a count, the chamber rules, cells per mL with every input required,
// and a flag when the counts of several squares scatter more than counting alone explains. Pure functions.
//
//   cellstats.poissonInterval(k, level = 0.95) -> { lo, hi, level }          exact two-sided interval for the mean of a Poisson count
//   cellstats.chambers                                                         the chamber list the interface reads
//   cellstats.concentration({ count, squares, dilution, chamber, depthMm, sideMm, level }) -> { perMl, loPerMl, hiPerMl, ... } or { error, field }
//   cellstats.dispersion(counts, { alpha = 0.05 }) -> { n, mean, variance, index, chi2, df, p, overdispersed }
//
// The interval is the one of Garwood (1951), "Fiducial limits for the Poisson distribution", Biometrika 38:437-442: the lower limit is the mean for which a count
// of k or more has probability alpha/2, the upper limit the mean for which a count of k or fewer has probability alpha/2. It is found here by solving those tail
// equations (regularised incomplete gamma, bisection), not by a normal approximation, and is exact for a true Poisson count (conservative, as such intervals are).
// It covers the randomness of counting cells only: dilution, pipetting, mixing and the person counting are not in it.
(function (root, factory) {
  const api = factory();
  if (typeof module === 'object' && module.exports) module.exports = api;
  else (root.CloneBio = root.CloneBio || {}).cellstats = api;
})(typeof self !== 'undefined' ? self : this, function () {
  'use strict';
  const C = {};

  /* ---- regularised incomplete gamma, by the series for x < a + 1 and the continued fraction otherwise (the classical split) ---- */
  function lnGamma(x) {                                    // Lanczos approximation, g = 7, n = 9
    const g = [0.99999999999980993, 676.5203681218851, -1259.1392167224028, 771.32342877765313, -176.61502916214059, 12.507343278686905, -0.13857109526572012, 9.9843695780195716e-6, 1.5056327351493116e-7];
    if (x < 0.5) return Math.log(Math.PI / Math.sin(Math.PI * x)) - lnGamma(1 - x);
    x -= 1; let a = g[0]; const t = x + 7.5;
    for (let i = 1; i < 9; i++) a += g[i] / (x + i);
    return 0.5 * Math.log(2 * Math.PI) + (x + 0.5) * Math.log(t) - t + Math.log(a);
  }
  function gammaP(a, x) {
    if (x <= 0) return 0;
    if (x < a + 1) { let ap = a, sum = 1 / a, del = sum; for (let n = 0; n < 1000; n++) { ap++; del *= x / ap; sum += del; if (Math.abs(del) < Math.abs(sum) * 1e-16) break; } return sum * Math.exp(-x + a * Math.log(x) - lnGamma(a)); }
    return 1 - gammaQcf(a, x);
  }
  function gammaQcf(a, x) {
    const tiny = 1e-300; let b = x + 1 - a, c = 1 / tiny, d = 1 / b, h = d;
    for (let i = 1; i < 1000; i++) { const an = -i * (i - a); b += 2; d = an * d + b; if (Math.abs(d) < tiny) d = tiny; c = b + an / c; if (Math.abs(c) < tiny) c = tiny; d = 1 / d; const del = d * c; h *= del; if (Math.abs(del - 1) < 1e-16) break; }
    return Math.exp(-x + a * Math.log(x) - lnGamma(a)) * h;
  }
  function gammaQ(a, x) { if (x <= 0) return 1; return x < a + 1 ? 1 - gammaP(a, x) : gammaQcf(a, x); }
  C._gammaP = gammaP; C._gammaQ = gammaQ;

  // P(X <= k) and P(X >= k) for a Poisson variable of mean m
  C.poissonCdf = (k, m) => k < 0 ? 0 : gammaQ(k + 1, m);
  C.poissonUpper = (k, m) => k <= 0 ? 1 : gammaP(k, m);
  C.chi2Upper = (x, df) => gammaQ(df / 2, x / 2);              // P(chi-square with df degrees of freedom >= x)

  C.poissonInterval = function (k, level) {
    level = level === undefined ? 0.95 : level;
    if (!(Number.isInteger(k) && k >= 0)) throw new Error('A count is a whole number of cells, zero or more.');
    if (!(level > 0 && level < 1)) throw new Error('The confidence level is between 0 and 1.');
    const t = (1 - level) / 2;
    const solve = (f, lo, hi) => { for (let i = 0; i < 300; i++) { const mid = (lo + hi) / 2; if (f(mid) < 0) lo = mid; else hi = mid; } return (lo + hi) / 2; };
    // lower: P(X >= k | m) rises with m; find where it equals t.  upper: P(X <= k | m) falls with m; find where it equals t.
    const lo = k === 0 ? 0 : solve(m => C.poissonUpper(k, m) - t, 0, k + 1);
    let hi = k + 10; while (C.poissonCdf(k, hi) > t) hi *= 2;
    const up = solve(m => t - C.poissonCdf(k, m), 0, hi);
    return { lo, hi: up, level };
  };

  /* ---- counting chambers ---- */
  // Square side and depth in millimetres; a square of side s and depth d holds s x s x d cubic millimetres = that many microlitres.
  // Boundary rule: the usual convention for a ruled square. Read it against the maker's sheet for your chamber (UNVERIFIED here).
  const RULE = 'Count cells inside the square and those touching its top and left lines; leave out those touching its bottom and right lines, so no cell is counted twice between neighbouring squares.';
  C.chambers = [
    { id: 'neubauer', label: 'Neubauer, large square (1 mm × 1 mm × 0.1 mm)', sideMm: 1, depthMm: 0.1, rule: RULE },
    { id: 'neubauer-s', label: 'Neubauer, small square (0.25 mm × 0.25 mm × 0.1 mm; 16 make a large one)', sideMm: 0.25, depthMm: 0.1, rule: RULE },
    { id: 'fuchs', label: 'Fuchs-Rosenthal, square (1 mm × 1 mm × 0.2 mm)', sideMm: 1, depthMm: 0.2, rule: RULE },
    { id: 'custom', label: 'Another chamber (set the side and depth below)', sideMm: null, depthMm: null, rule: RULE }
  ];
  C.chamber = id => C.chambers.find(c => c.id === id) || null;
  C.squareVolumeUl = (sideMm, depthMm) => sideMm * sideMm * depthMm;

  C.LOW_COUNT_HALF_WIDTH = 0.20;
  // input: { count, squares, dilution, chamber: id, depthMm?, sideMm?, level? }. Nothing is assumed: a missing field is an error naming the field.
  C.concentration = function (inp) {
    const fail = (field, msg) => ({ error: msg, field });
    inp = inp || {};
    const num = v => (v === '' || v === null || v === undefined) ? NaN : Number(v);
    const count = num(inp.count), squares = num(inp.squares), dilution = num(inp.dilution);
    if (!Number.isInteger(count) || count < 0) return fail('count', 'The count must be a whole number of cells, zero or more.');
    if (!(squares > 0)) return fail('squares', 'Enter how many squares were counted.');
    if (!(dilution >= 1)) return fail('dilution', 'Enter the dilution factor (1 if the sample was not diluted, 2 for a 1:1 mix with trypan blue). It is never assumed.');
    const ch = C.chamber(inp.chamber);
    if (!ch) return fail('chamber', 'Choose a counting chamber.');
    const depth = inp.depthMm !== undefined && inp.depthMm !== '' && inp.depthMm !== null ? num(inp.depthMm) : ch.depthMm;
    if (ch.id === 'custom' && !(depth > 0)) return fail('depthMm', 'A chamber that is not on the list needs its depth in millimetres.');
    if (!(depth > 0)) return fail('depthMm', 'Enter the depth of the chamber in millimetres.');
    const side = ch.id === 'custom' ? num(inp.sideMm) : (inp.sideMm !== undefined && inp.sideMm !== '' && inp.sideMm !== null ? num(inp.sideMm) : ch.sideMm);
    if (!(side > 0)) return fail('sideMm', 'A chamber that is not on the list needs the side of its counting square in millimetres.');
    const volumeUl = squares * C.squareVolumeUl(side, depth), level = inp.level === undefined ? 0.95 : inp.level;
    const iv = C.poissonInterval(count, level), f = 1000 * dilution / volumeUl;           // cells per mL: count / volume (µL) x 1000 µL per mL x dilution
    const perMl = count * f, loPerMl = iv.lo * f, hiPerMl = iv.hi * f;
    const rel = count > 0 ? (iv.hi - iv.lo) / 2 / count : Infinity, notes = [];
    const lowCount = rel > C.LOW_COUNT_HALF_WIDTH;
    if (lowCount) notes.push(count === 0 ? 'No cells were counted: the interval says only that the concentration is below ' + hiPerMl.toExponential(2) + ' per mL (at ' + Math.round(level * 100) + '%).' : 'Only ' + count + ' cells were counted, so the interval is about ±' + Math.round(rel * 100) + '% of the count: count more squares for a tighter figure.');
    notes.push('The interval covers counting only, not dilution, pipetting or mixing.');
    return { perMl, loPerMl, hiPerMl, count, squares, dilution, depthMm: depth, sideMm: side, volumeUl, level, interval: iv, relHalfWidth: rel, lowCount, notes };
  };

  // counts of several squares of the same sample: more scatter than a Poisson count explains points to uneven mixing, clumping or counting differences
  C.dispersion = function (counts, o) {
    o = o || {}; const alpha = o.alpha === undefined ? 0.05 : o.alpha, c = (counts || []).filter(v => Number.isFinite(v) && v >= 0), n = c.length;
    if (n < 2) return { error: 'Two or more squares are needed to judge scatter.' };
    const mean = c.reduce((a, b) => a + b, 0) / n;
    if (mean === 0) return { n, mean, variance: 0, index: null, chi2: null, df: n - 1, p: null, overdispersed: false, note: 'All counts are zero: no scatter to judge.' };
    const ss = c.reduce((a, b) => a + (b - mean) * (b - mean), 0), variance = ss / (n - 1), chi2 = ss / mean, p = C.chi2Upper(chi2, n - 1);
    const over = p < alpha;
    return { n, mean, variance, index: variance / mean, chi2, df: n - 1, p, overdispersed: over,
      note: over ? 'The counts differ more than counting chance explains (index of dispersion ' + (variance / mean).toFixed(2) + ', p = ' + p.toPrecision(2) + '): mix the sample again, or count more squares, before trusting the interval.' : null };
  };
  return C;
});
