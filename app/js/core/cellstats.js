// Counting statistics for the Cell Counter (spec W1-06, B11): an exact interval on a count, the chamber rules, cells per mL with every input required,
// and a flag when the counts of several squares scatter more than counting alone explains. Pure functions.
//
//   cellstats.poissonInterval(k, level = 0.95) -> { lo, hi, level }          exact two-sided interval for the mean of a Poisson count
//   cellstats.chambers                                                         the chamber list the interface reads
//   cellstats.concentration({ count, squares, dilution, chamber, depthMm, sideMm, level }) -> { perMl, loPerMl, hiPerMl, ... } or { error, field }
//   cellstats.dispersion(counts, { alpha = 0.05 }) -> { n, mean, variance, index, chi2, df, p, overdispersed }
//   cellstats.aggregate(items, opts) -> { n, mean, sd, sem, total, counts, excluded, stale, ... }   mean of the counts of several pictures
//   cellstats.concentrationOfMean(aggregate, { squares, ... }) -> same as concentration, for the mean count of the pictures
//
// The interval is the one of Garwood (1936), "Fiducial limits for the Poisson distribution", Biometrika 28:437-442 (year and volume corrected 2026-11-18 from the Crossref record; an earlier note said 1951 and 38): the lower limit is the mean for which a count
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
  C._gammaP = gammaP; C._gammaQ = gammaQ; C.lnGamma = lnGamma;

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
  // Boundary rule, set by the owner of this program (2026-11-18): a cell on a line of the square is counted when more than a quarter of it
  // (25 percent) lies inside the square, and left out otherwise. This is the owner's own convention, not the common top-and-left one.
  const RULE = 'Count a cell if more than 25% of it lies inside the square (cells on a line included); leave out a cell with 25% or less inside.';
  C.chambers = [
    { id: 'neubauer', label: 'Neubauer, large square (1 mm × 1 mm × 0.1 mm)', sideMm: 1, depthMm: 0.1, rule: RULE },
    { id: 'neubauer-s', label: 'Neubauer, small square (0.25 mm × 0.25 mm × 0.1 mm; 16 make a large one)', sideMm: 0.25, depthMm: 0.1, rule: RULE },
    { id: 'fuchs', label: 'Fuchs-Rosenthal, square (1 mm × 1 mm × 0.2 mm)', sideMm: 1, depthMm: 0.2, rule: RULE },
    { id: 'custom', label: 'Another chamber (set the side and depth below)', sideMm: null, depthMm: null, rule: RULE }
  ];
  C.chamber = id => C.chambers.find(c => c.id === id) || null;
  C.squareVolumeUl = (sideMm, depthMm) => sideMm * sideMm * depthMm;

  C.LOW_COUNT_HALF_WIDTH = 0.20;
  // The default limits below are conventions of this program, not published standards (owner decision 2026-11-21, spec W1-06 section 7 Q4).
  C.CONVENTIONS = Object.freeze([
    { key: 'lowCountHalfWidth', value: 0.20, text: 'A count is called low when its interval is wider than 20% of the count either side. This limit is a convention of this program, not a published standard.' },
    { key: 'dispersionAlpha', value: 0.05, text: 'Scatter between squares is called more than counting explains when the chance of it is under 5%. This level is a convention of this program, not a published standard.' }
  ]);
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
    if (lowCount) notes.push(count === 0 ? 'No cells were counted: the interval says only that the concentration is below ' + hiPerMl.toExponential(2) + ' per mL (at ' + Math.round(level * 100) + '%).' : 'Only ' + count + ' cells were counted, so the interval is about ±' + Math.round(rel * 100) + '% of the count: count more squares for a tighter figure. The 20% limit for "low" is a convention of this program, not a published standard.');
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
      note: over ? 'The counts differ more than counting chance explains (index of dispersion ' + (variance / mean).toFixed(2) + ', p = ' + p.toPrecision(2) + '): mix the sample again, or count more squares, before trusting the interval. The 5% level is a convention of this program, not a published standard.' : null };
  };

  /* ---- several pictures of the same sample: the mean of their counts ---- */
  // items: [{ name, count, stale? }]. A picture whose count is null, undefined or not a number has not been counted and is left out of the mean (and named in
  // `excluded`); a picture counted with settings that have since changed stays in, and is named in `stale`. A count of zero is a count and stays in.
  // sd is the sample standard deviation (n - 1), null for one picture; sem = sd / sqrt(n).
  C.aggregate = function (items) {
    items = items || [];
    const used = items.filter(it => it && typeof it.count === 'number' && Number.isFinite(it.count) && it.count >= 0);
    const excluded = items.filter(it => !used.includes(it)).map(it => (it && it.name) || '');
    const stale = used.filter(it => it.stale).map(it => it.name || '');
    const counts = used.map(it => it.count), n = counts.length, total = counts.reduce((a, b) => a + b, 0);
    if (!n) return { n: 0, mean: null, sd: null, sem: null, total: 0, counts, excluded, stale, error: 'No picture has been counted yet.' };
    const mean = total / n, sd = n > 1 ? Math.sqrt(counts.reduce((a, b) => a + (b - mean) * (b - mean), 0) / (n - 1)) : null;
    return { n, mean, sd, sem: sd === null ? null : sd / Math.sqrt(n), total, counts, excluded, stale };
  };
  // Cells per mL from the mean count of n pictures, each of the same `squares` counted. The mean over n pictures of count / volume equals the sum of the counts over
  // n times the volume, so the interval is the exact one for the summed count over n times the squares (counting scatter only; the scatter between pictures is the sd above).
  C.concentrationOfMean = function (agg, inp) {
    if (!agg || !agg.n) return { error: 'No picture has been counted yet.', field: 'count' };
    inp = inp || {};
    const sq = inp.squares === '' || inp.squares === null || inp.squares === undefined ? NaN : Number(inp.squares);
    if (!Number.isInteger(agg.total)) return { error: 'The counts must be whole numbers of cells.', field: 'count' };
    const r = C.concentration(Object.assign({}, inp, { count: agg.total, squares: sq * agg.n }));
    if (r.error) return r;
    r.pictures = agg.n; r.squaresPerPicture = sq; r.meanCount = agg.mean;
    r.notes.unshift('Mean of ' + agg.n + ' picture' + (agg.n === 1 ? '' : 's') + ', each taken as ' + sq + ' square' + (sq === 1 ? '' : 's') + '.');
    return r;
  };

  /* ---- Wave 2 slice C (B13): viability, colony counting, confluence, size distribution ---- */
  // Where each method comes from; the interface prints these under the result. Checked 2026-11-18 (how is stated per entry); nothing here is written from memory now.
  C.METHODS = {
    // Wilson: citation confirmed in Crossref (doi 10.1080/01621459.1927.10502953); the formula in C.wilson matches the upper and lower limits printed in the NIST/SEMATECH e-Handbook of Statistical Methods, section 7.2.4.1 (https://www.itl.nist.gov/div898/handbook/prc/section2/prc241.htm, read 2026-11-18).
    wilson: 'Wilson EB (1927) Probable inference, the law of succession, and statistical inference. J Am Stat Assoc 22:209-212 (score interval for a proportion).',
    // Garwood: citation confirmed in Crossref (doi 10.1093/biomet/28.3-4.437); the equal-tail form is as described in Zielinski W, The shortest confidence interval for Poisson mean, arXiv:2104.05620 (read 2026-11-18). Garwood's own paper was not read.
    garwood: 'Garwood F (1936) Fiducial limits for the Poisson distribution. Biometrika 28:437-442 (exact interval for a count).',
    // trypan: staining wording checked against the STEMCELL Technologies hemocytometer protocol PR00001 v1.0.0 (https://www.stemcell.com/how-to-count-cells-with-a-hemocytometer.html, read 2026-11-18); the same protocol mixes an equal volume of 0.4% trypan blue with the sample (dilution factor 2) and counts the unstained cells as viable. Viability as live over live plus dead is the definition, not stated as a formula there.
    trypan: 'Trypan blue exclusion: cells with an intact membrane stay unstained and are counted live; stained cells (membrane compromised) are counted dead. Viability is live over live plus dead.',
    // chamber formula: cells per mL = average count per square x dilution factor x 10^4 for a large square (1 mm x 1 mm x 0.1 mm = 10^-4 mL) is the STEMCELL protocol's equation (same URL); C.concentration generalises it by the square volume.
    // cfu: FDA Bacteriological Analytical Manual chapter 3 (January 2026 edition, PDF read in full, https://www.fda.gov/food/laboratory-methods-food/bam-chapter-3-aerobic-plate-count): counts are taken as Poisson, concentration of a plate is its colony count divided by the volume of original sample it received (dilution ratio times inoculum), and plates are pooled weighted by volume, which equals total colonies over total volume when no plate is too numerous. Checked 2026-11-18.
    cfu: 'Colony-forming units per mL: colonies counted, divided by the volume plated, times the dilution factor of the plated dilution (FDA Bacteriological Analytical Manual, chapter 3, January 2026). The countable range is a convention that differs between bodies: 30 to 300 per plate (USDA, AOAC, used here), 25 to 250 (APHA) or 15 to 300 (ISO), as listed in that chapter.',
    confluence: 'Confluence here is the share of the picture covered by the objects found; it is not a segmentation of a cell layer.'
  };
  // Checked 2026-11-18 in FDA BAM chapter 3 (January 2026 edition, https://www.fda.gov/media/191248/download): "Colony counting range (per plate) using pour plate
  // method is 30-300 by USDA (14) and AOAC (3). 25-250 by APHA (1) and APHA (2) and 15-300 by ISO (11)"; the BAM itself adopted 15-300 in March 2025. So 30 to 300 is a
  // real published convention but not the only one; the program uses it as its default and `others` lists the rest. ISO 7218 itself was not read.
  C.COUNTABLE_RANGE = { lo: 30, hi: 300, status: 'VERIFIED', source: 'FDA BAM chapter 3 (January 2026): 30-300 per plate is the USDA and AOAC convention', checked: '2026-11-18',
    others: [{ lo: 25, hi: 250, by: 'APHA' }, { lo: 15, hi: 300, by: 'ISO (also adopted by the BAM since March 2025)' }] };

  // Wilson score interval for k of n (z from the two-sided level; the normal quantile is found by bisection on erf, so no table is used)
  function normalQuantile(p) {
    // P(Z <= z) = 1/2 + sign(z) P(1/2, z^2/2) / 2, with P the regularised incomplete gamma function; the quantile is found by bisection
    const cdf = z => 0.5 + (z >= 0 ? 1 : -1) * gammaP(0.5, z * z / 2) / 2;
    let lo = -10, hi = 10;
    for (let i = 0; i < 200; i++) { const mid = (lo + hi) / 2; if (cdf(mid) < p) lo = mid; else hi = mid; }
    return (lo + hi) / 2;
  }
  C.normalQuantile = normalQuantile;
  C.wilson = function (k, n, level) {
    level = level === undefined ? 0.95 : level;
    if (!(Number.isInteger(k) && Number.isInteger(n) && k >= 0 && n > 0 && k <= n)) throw new Error('Wilson interval: k and n must be whole numbers with 0 <= k <= n and n > 0.');
    const z = normalQuantile(1 - (1 - level) / 2), p = k / n, d = 1 + z * z / n;
    const centre = (p + z * z / (2 * n)) / d, half = z * Math.sqrt(p * (1 - p) / n + z * z / (4 * n * n)) / d;
    return { p, lo: k === 0 ? 0 : Math.max(0, centre - half), hi: k === n ? 1 : Math.min(1, centre + half), level, z };
  };

  // Trypan-blue viability from typed counts. With a chamber (and squares and dilution) the cells per mL are given too, as live and total.
  C.viability = function (inp) {
    inp = inp || {};
    const live = Number(inp.live), dead = Number(inp.dead);
    if (!Number.isInteger(live) || live < 0) return { error: 'The live count must be a whole number, zero or more.', field: 'live' };
    if (!Number.isInteger(dead) || dead < 0) return { error: 'The dead count must be a whole number, zero or more.', field: 'dead' };
    const total = live + dead;
    if (total === 0) return { error: 'No cells were counted, so there is no viability to give.', field: 'live' };
    const w = C.wilson(live, total, inp.level);
    const out = { live, dead, total, viability: w.p, lo: w.lo, hi: w.hi, level: w.level, liveConc: null, totalConc: null, concentrationError: null, citation: C.METHODS.wilson + ' ' + C.METHODS.trypan,
      notes: ['The interval covers counting only; staining time and the person counting move viability too.'] };
    if (inp.chamber) {
      const base = { squares: inp.squares, dilution: inp.dilution, chamber: inp.chamber, depthMm: inp.depthMm, sideMm: inp.sideMm, level: inp.level };
      const a = C.concentration(Object.assign({ count: live }, base));
      if (a.error) out.concentrationError = { error: a.error, field: a.field };           // the proportion stands; the cells per mL are refused with the reason
      else { out.liveConc = a; out.totalConc = C.concentration(Object.assign({ count: total }, base)); }
    }
    return out;
  };

  // Colony-forming units. colonies: counts per plate; volumePlatedMl: volume put on each plate; dilutionFactor: how many times the sample was diluted for the plated dilution (1e4 for 10^-4).
  C.cfu = function (inp) {
    inp = inp || {};
    const plates = Array.isArray(inp.colonies) ? inp.colonies.map(Number) : [];
    if (!plates.length || plates.some(c => !Number.isInteger(c) || c < 0)) return { error: 'Enter the colonies counted on each plate as whole numbers (zero or more).', field: 'colonies' };
    const vol = Number(inp.volumePlatedMl), dil = Number(inp.dilutionFactor);
    if (!(vol > 0)) return { error: 'Enter the volume plated on each plate, in mL.', field: 'volumePlatedMl' };
    if (!(dil >= 1)) return { error: 'Enter the dilution factor of the plated dilution (1 for undiluted, 10000 for a 10^-4 dilution). It is never assumed.', field: 'dilutionFactor' };
    const range = inp.range || C.COUNTABLE_RANGE, total = plates.reduce((a, b) => a + b, 0), volume = vol * plates.length, f = dil / volume;
    const iv = C.poissonInterval(total, inp.level), notes = [];
    plates.forEach((c, i) => { if (c < range.lo || c > range.hi) notes.push('Plate ' + (i + 1) + ' has ' + c + ' colonies, outside the usual countable range of ' + range.lo + ' to ' + range.hi + (c === 0 ? '; zero colonies gives only an upper limit.' : '.')); });
    notes.push('The interval covers counting only, not the dilution series or the volume pipetted.');
    return { cfuPerMl: total * f, loPerMl: iv.lo * f, hiPerMl: iv.hi * f, total, plates: plates.length, volumeMl: volume, dilutionFactor: dil, upperLimitOnly: total === 0, level: iv.level, outsideRange: plates.map((c, i) => (c < range.lo || c > range.hi ? i : -1)).filter(i => i >= 0), notes, citation: C.METHODS.cfu + ' ' + C.METHODS.garwood };
  };

  C.confluence = function (inp) {
    inp = inp || {};
    const cov = Number(inp.coveredPixels), tot = Number(inp.totalPixels);
    if (!(tot > 0)) return { error: 'The picture area must be more than zero.', field: 'totalPixels' };
    if (!(cov >= 0) || cov > tot) return { error: 'The covered area must be between zero and the picture area.', field: 'coveredPixels' };
    return { percent: 100 * cov / tot, coveredPixels: cov, totalPixels: tot, description: C.METHODS.confluence };
  };

  // Sizes of the counted objects. Bins are half open, [k w, (k + 1) w), starting at 0; counts add up to n.
  C.sizeDistribution = function (diametersPx, o) {
    o = o || {};
    const d = (diametersPx || []).filter(v => Number.isFinite(v) && v > 0);
    if (!d.length) return { error: 'There are no sizes to describe.' };
    const scale = o.umPerPixel > 0 ? o.umPerPixel : 1, unit = o.umPerPixel > 0 ? 'um' : 'px';
    const v = d.map(x => x * scale).sort((a, b) => a - b), n = v.length, mean = v.reduce((a, b) => a + b, 0) / n;
    const sd = n > 1 ? Math.sqrt(v.reduce((a, b) => a + (b - mean) * (b - mean), 0) / (n - 1)) : null, median = n % 2 ? v[n >> 1] : (v[n / 2 - 1] + v[n / 2]) / 2;
    let w = o.binWidth;
    if (!(w > 0)) { const raw = (v[n - 1] || 1) / 10, p = Math.pow(10, Math.floor(Math.log10(raw))), m = raw / p; w = (m <= 1 ? 1 : m <= 2 ? 2 : m <= 5 ? 5 : 10) * p; }
    const nb = Math.floor(v[n - 1] / w) + 1, bins = Array.from({ length: nb }, (_, k) => ({ from: k * w, to: (k + 1) * w, count: 0 }));
    for (const x of v) bins[Math.floor(x / w)].count++;
    return { n, unit, mean, median, sd, min: v[0], max: v[n - 1], binWidth: w, bins, calibrated: o.umPerPixel > 0 };
  };
  return C;
});
