// @ts-check
// qPCR analysis (Wave 3 slice D, B18): amplification efficiency from a standard curve, relative quantification that uses that efficiency, the choice of
// reference genes by their stability across samples, and a melt-curve peak call from exported melt data. Pure functions; the Cq values come from the
// qPCR import of core/plate.js (P.parseQpcrText and P.qpcrGroups).
//
//   const Q = CloneBio.qpcr;
//   Q.efficiencyFromSlope(slope)                  -> { efficiency, percent }            E = 10^(-1/slope); 2 is a perfect doubling each cycle
//   Q.standardCurve(points, { level })            points [{ quantity, cq }] -> { slope, intercept, r2, n, efficiency, percent, interval, slopeInterval, warnings }
//   Q.relativeQuant(groups, { targets, references, calibrator, efficiencies, defaultEfficiency }) -> { rows, notes }   groups from P.qpcrGroups
//   Q.geNorm(groups, { genes, efficiencies })     -> { ranking: [{ gene, m }], steps, dropped } reference-gene stability, most stable first
//   Q.parseMeltText(text)                         -> { kind, wells: { A1: [{ temp, value }] }, columns, preamble }   long table: well, temperature, signal
//   Q.callPeaks(curve, { kind, smooth, minRelHeight, expectedTm, tolerance }) -> { peaks: [{ tm, height, relHeight }], call, notes }
//
// Sources. Efficiency from the slope of Cq against log10(quantity): E = 10^(-1/slope) (Rasmussen R (2001) Quantification on the LightCycler, in Meuer S et
// al. eds, Rapid Cycle Real-time PCR, Springer; also Pfaffl 2001). Relative quantification with the efficiency of each gene: ratio = E_target^(dCq target)
// / E_reference^(dCq reference), dCq being the Cq of the calibrator minus the Cq of the sample (Pfaffl MW (2001) A new mathematical model for relative
// quantification in real-time RT-PCR. Nucleic Acids Res 29:e45). With E = 2 for both genes this is 2^-ddCq (Livak KJ, Schmittgen TD (2001) Methods
// 25:402-408). Several reference genes are combined by their geometric mean (Vandesompele J et al. (2002) Genome Biol 3:research0034). The spread of a
// ratio is carried through in log space from the standard deviations of the replicate Cq values and shown as one standard deviation either side, as
// Livak and Schmittgen show 2^-(ddCq +/- s). Stability M of a reference gene is the mean over the other genes of the standard deviation, across samples,
// of the log2 ratio of their relative quantities; the gene with the largest M is dropped and the rest recomputed until two remain (Vandesompele 2002).
// A relative quantity of gene g in sample s is E_g^(Cq_min - Cq_s), where Cq_min is the smallest Cq of that gene.
// A well with no Cq (undetermined) is never turned into a number: a sample missing a Cq the calculation needs gets no ratio and says why.
//
// UNVERIFIED conventions (options, not facts): see Q.DEFAULTS. A Tm window and a minimum peak height are settings chosen for this program, and the range
// of efficiency usually called acceptable is a common rule of thumb written from memory; each carries status 'UNVERIFIED' and none is hidden.
(/** @param {any} root @param {Function} factory */ function (root, factory) {
  const load = (/** @type {string} */ n) => ((typeof module === 'object' && module.exports) ? require('./' + n + '.js') : root.CloneBio[n]);
  const api = factory(load('plate'), load('repstats'));
  if (typeof module === 'object' && module.exports) module.exports = api;
  // @ts-ignore the UMD attach line builds the namespace object on first use
  else (root.CloneBio = root.CloneBio || {}).qpcr = api;
})(typeof self !== 'undefined' ? self : this, function (/** @type {any} */ P, /** @type {any} */ rs) {
  'use strict';
  /** @type {any} */
  const Q = {};
  Q.DEFAULTS = {
    efficiencyRange: { lo: 90, hi: 110, status: 'UNVERIFIED', source: null, note: 'A rule of thumb: an efficiency of 90 to 110 percent is often called acceptable. Written from memory, not checked against a guideline.' },
    minRelHeight: { value: 0.2, status: 'UNVERIFIED', source: null, note: 'A peak counts only if it is at least this fraction of the tallest peak. A setting chosen for this program.' },
    tmTolerance: { value: 1.0, status: 'UNVERIFIED', source: null, note: 'The width in degrees C within which a peak is said to match the expected melting temperature. A setting chosen for this program.' },
    smoothingPoints: { value: 3, status: 'UNVERIFIED', source: null, note: 'Points in the moving average applied before peaks are looked for.' },
    defaultEfficiency: { value: 2, status: 'assumption', source: 'Livak and Schmittgen 2001', note: 'A perfect doubling each cycle, used only when no efficiency is given, and said so in the result.' }
  };
  const finite = (/** @type {any} */ v) => typeof v === 'number' && Number.isFinite(v);
  const t95 = (/** @type {number} */ level, /** @type {number} */ df) => rs.tQuantile(1 - (1 - level) / 2, df);

  Q.efficiencyFromSlope = function (/** @type {number} */ slope) {
    if (!finite(slope) || slope === 0) return { efficiency: null, percent: null, error: 'A slope of zero or no number gives no efficiency.' };
    const e = Math.pow(10, -1 / slope);
    return { efficiency: e, percent: (e - 1) * 100 };
  };

  /** @returns {any} */
  Q.standardCurve = function (/** @type {{quantity:number,cq:number|null}[]} */ points, /** @type {any} */ opts) {
    const level = (opts && opts.level) || 0.95, left = [], pts = [];
    (points || []).forEach((q, i) => { if (!q || !finite(q.quantity) || !(q.quantity > 0)) left.push({ index: i, why: 'the quantity must be above zero' }); else if (!finite(q.cq)) left.push({ index: i, why: 'no Cq (undetermined wells are left out, not counted as a number)' }); else pts.push({ x: Math.log10(q.quantity), y: /** @type {number} */ (q.cq) }); });
    if (new Set(pts.map(p => p.x)).size < 3) return { error: 'A standard curve needs at least 3 different quantities with a Cq; there are ' + new Set(pts.map(p => p.x)).size + '.', leftOut: left };
    const n = pts.length, mx = pts.reduce((a, p) => a + p.x, 0) / n, my = pts.reduce((a, p) => a + p.y, 0) / n;
    let sxx = 0, sxy = 0, syy = 0; for (const p of pts) { sxx += (p.x - mx) ** 2; sxy += (p.x - mx) * (p.y - my); syy += (p.y - my) ** 2; }
    const slope = sxy / sxx, intercept = my - slope * mx, rss = Math.max(0, syy - slope * sxy), r2 = syy > 0 ? 1 - rss / syy : 1;
    if (!(slope < 0)) return { error: 'The slope is ' + (slope === 0 ? 'zero' : 'positive') + ': Cq should fall as the quantity rises, so no efficiency can be read. Check the quantities and the Cq values.', leftOut: left, slope };
    const eff = Q.efficiencyFromSlope(slope);
    if (eff.error) return { error: eff.error, leftOut: left };
    const warnings = [];
    let slopeInterval = null, interval = null;
    if (n > 2) {
      const se = Math.sqrt(rss / (n - 2) / sxx), t = t95(level, n - 2);
      slopeInterval = { lo: slope - t * se, hi: slope + t * se, se, level, df: n - 2 };
      // the efficiency is a decreasing function of |slope|, so the ends map to each other
      const a = Q.efficiencyFromSlope(slopeInterval.lo), b = Q.efficiencyFromSlope(slopeInterval.hi);
      if (slopeInterval.lo < 0 && slopeInterval.hi < 0 && a.efficiency !== null && b.efficiency !== null) interval = { lo: Math.min(a.efficiency, b.efficiency), hi: Math.max(a.efficiency, b.efficiency), level };
      else warnings.push('The interval of the slope reaches zero, so no interval of the efficiency can be given.');
    }
    const R = Q.DEFAULTS.efficiencyRange, pc = eff.percent;
    if (pc < R.lo || pc > R.hi) warnings.push('The efficiency is ' + pc.toFixed(1) + ' percent, outside ' + R.lo + ' to ' + R.hi + ' percent (an UNVERIFIED rule of thumb).');
    if (n < 5) warnings.push('Fewer than 5 points: the efficiency is poorly determined.');
    return { slope, intercept, r2, n, efficiency: eff.efficiency, percent: eff.percent, interval, slopeInterval, warnings, leftOut: left, form: 'Cq = intercept + slope * log10(quantity); E = 10^(-1/slope)' };
  };

  /* groups: P.qpcrGroups output [{ sample, target, values, summary }] */
  function meanSd(/** @type {any[]} */ groups, /** @type {string} */ sample, /** @type {string} */ target) {
    const g = groups.find(x => x.sample === sample && x.target === target);
    if (!g || !g.values.length) return null;
    const s = rs.summarise(g.values);
    return { mean: s.mean, sd: g.values.length > 1 ? s.sd : null, n: g.values.length };
  }

  /** @returns {any} */
  Q.relativeQuant = function (/** @type {any[]} */ groups, /** @type {any} */ o) {
    o = o || {};
    const targets = o.targets || [], refs = o.references || [], cal = o.calibrator, notes = [];
    if (!targets.length) return { error: 'Choose at least one target gene.' };
    if (!refs.length) return { error: 'Choose at least one reference gene.' };
    if (targets.some((/** @type {string} */ t) => refs.includes(t))) return { error: 'A gene cannot be both a target and a reference.' };
    if (cal === undefined || cal === '') return { error: 'Choose the calibrator sample (the one every ratio is relative to).' };
    const samples = [...new Set(groups.map(g => g.sample))];
    if (!samples.includes(cal)) return { error: 'The calibrator "' + cal + '" is not one of the samples.' };
    const ef = o.efficiencies || {}, def = o.defaultEfficiency === undefined ? Q.DEFAULTS.defaultEfficiency.value : o.defaultEfficiency;
    const E = (/** @type {string} */ g) => (finite(ef[g]) && ef[g] > 1 ? ef[g] : def);
    for (const g of targets.concat(refs)) { if (!(finite(ef[g]) && ef[g] > 1)) notes.push('No efficiency was given for ' + g + ', so ' + def + ' (a perfect doubling) was assumed.'); else if (ef[g] > 2.05) notes.push('The efficiency given for ' + g + ' is above 2 (' + ef[g] + '), which cannot be real; check the standard curve.'); }
    const rows = [];
    for (const target of targets) {
      for (const s of samples) {
        const row = { sample: s, target, ratio: null, log2Ratio: null, range: null, reason: /** @type {string|null} */ (null), isCalibrator: s === cal };
        const parts = [{ gene: target, w: 1 }].concat(refs.map((/** @type {string} */ r) => ({ gene: r, w: -1 / refs.length })));
        let lnRatio = 0, variance = 0, missing = null, noSd = false;
        for (const p of parts) {
          const a = meanSd(groups, s, p.gene), b = meanSd(groups, cal, p.gene);
          if (!a) { missing = p.gene + ' has no Cq in ' + s; break; }
          if (!b) { missing = p.gene + ' has no Cq in the calibrator ' + cal; break; }
          // ln of the relative quantity of the gene: (Cq calibrator - Cq sample) ln E; the ratio's log is target term minus the mean of the reference terms
          const lnE = Math.log(E(p.gene)), coeff = p.gene === target ? 1 : -1 / refs.length;
          lnRatio += coeff * (b.mean - a.mean) * lnE;
          if (a.sd === null || b.sd === null) noSd = true; else variance += (coeff * lnE) ** 2 * (a.sd ** 2 + b.sd ** 2);
        }
        if (missing) { row.reason = missing + ', so no ratio was calculated (an undetermined well is not replaced by a number).'; rows.push(row); continue; }
        row.ratio = Math.exp(lnRatio); row.log2Ratio = lnRatio / Math.LN2;
        if (s === cal) { row.range = null; row.ratio = 1; row.log2Ratio = 0; row.reason = 'the calibrator'; }
        else if (noSd) row.reason = 'a gene has a single replicate in this sample or the calibrator, so there is no spread';
        else row.range = { lo: Math.exp(lnRatio - Math.sqrt(variance)), hi: Math.exp(lnRatio + Math.sqrt(variance)), what: 'one standard deviation either side, carried through in log space' };
        rows.push(row);
      }
    }
    notes.push('Ratio = E_target^(Cq calibrator - Cq sample) over the geometric mean of the same quantity for ' + (refs.length > 1 ? 'the ' + refs.length + ' reference genes' : 'the reference gene') + ' (Pfaffl 2001; with E = 2 this is the 2^-ddCq of Livak and Schmittgen 2001).');
    if (groups.some(g => g.values.length === 1 && g.sample !== cal)) notes.push('A single replicate has no spread; treat its ratio as a point estimate.');
    return { rows, notes, efficienciesUsed: Object.fromEntries(targets.concat(refs).map((/** @type {string} */ g) => [g, E(g)])) };
  };

  /** @returns {any} */
  Q.geNorm = function (/** @type {any[]} */ groups, /** @type {any} */ o) {
    o = o || {};
    const genes = (o.genes || []).slice(), ef = o.efficiencies || {};
    if (genes.length < 3) return { error: 'Reference-gene stability is judged by comparing genes with each other: give at least 3 candidate genes (with 2, only their agreement can be shown).' };
    const all = [...new Set(groups.map(g => g.sample))], dropped = [], samples = [];
    for (const s of all) { const miss = genes.filter((/** @type {string} */ g) => !meanSd(groups, s, g)); if (miss.length) dropped.push({ sample: s, missing: miss }); else samples.push(s); }
    if (samples.length < 3) return { error: 'At least 3 samples with a Cq for every candidate gene are needed; there are ' + samples.length + '.', dropped };
    const E = (/** @type {string} */ g) => (finite(ef[g]) && ef[g] > 1 ? ef[g] : 2);
    /** @type {any} */ const cq = {}; for (const g of genes) cq[g] = samples.map(s => /** @type {any} */ (meanSd(groups, s, g)).mean);
    const log2q = (/** @type {string} */ g) => { const mn = Math.min(...cq[g]); return cq[g].map((/** @type {number} */ c) => (mn - c) * Math.log2(E(g))); };
    const L = Object.fromEntries(genes.map((/** @type {string} */ g) => [g, log2q(g)]));
    const sd = (/** @type {number[]} */ a) => { const m = a.reduce((x, y) => x + y, 0) / a.length; return Math.sqrt(a.reduce((x, y) => x + (y - m) ** 2, 0) / (a.length - 1)); };
    const mOf = (/** @type {string[]} */ set) => set.map(g => ({ gene: g, m: set.filter(k => k !== g).reduce((a, k) => a + sd(L[g].map((/** @type {number} */ v, /** @type {number} */ i) => v - L[k][i])), 0) / (set.length - 1) }));
    let set = genes.slice(); const steps = []; /** @type {any[]} */ const order = [];
    while (set.length > 2) {
      const ms = mOf(set).sort((a, b) => a.m - b.m); steps.push({ genes: set.slice(), m: ms.map(x => ({ gene: x.gene, m: x.m })) });
      const worst = ms[ms.length - 1]; order.unshift({ gene: worst.gene, m: worst.m }); set = set.filter(g => g !== worst.gene);
    }
    const last = mOf(set).sort((a, b) => a.m - b.m); steps.push({ genes: set.slice(), m: last });
    const ranking = /** @type {any[]} */ (last.map(x => ({ gene: x.gene, m: x.m, note: 'the last two genes cannot be told apart: M is the same for both' }))).concat(order);
    return { ranking, steps, dropped, samples, notes: ['M is the mean standard deviation, across ' + samples.length + ' samples, of the log2 ratio of a gene to each other candidate; smaller is more stable (Vandesompele et al. 2002).', 'Genes that are co-regulated can look stable together; choose candidates from different pathways.'] };
  };

  /* ---- melt data ---- */
  /** @returns {any} */
  Q.parseMeltText = function (/** @type {string} */ text, /** @type {any} */ opts) {
    const T = P.textTools, ls = T.lines(text, opts), d = T.delimiterOf(ls.filter((/** @type {string} */ l) => l.trim() !== ''));
    for (let i = 0; i < ls.length; i++) {
      if (ls[i].trim() === '') continue;
      const head = T.splitLine(ls[i], d).map(T.norm), iw = T.idx(head, P.HEADERS.well), it = T.idx(head, P.HEADERS.temperature), iv = T.idx(head, P.HEADERS.melt);
      if (iw < 0 || it < 0 || iv < 0) continue;
      /** @type {any} */ const wells = {};
      for (let k = i + 1; k < ls.length; k++) {
        if (ls[k].trim() === '') continue;
        const f = T.splitLine(ls[k], d), well = T.wellAt(f[iw], k + 1), tt = T.number(f[it] === undefined ? '' : f[it], d, k + 1, well + ' temperature'), vv = T.number(f[iv] === undefined ? '' : f[iv], d, k + 1, well);
        if (tt.v === null || vv.v === null) continue;
        (wells[well] = wells[well] || []).push({ temp: tt.v, value: vv.v });
      }
      if (!Object.keys(wells).length) throw new P.ReadError('NO_DATA', 'The melt header was found but no readings follow it.', i + 1);
      const kind = /d.*\/dt|derivative/.test(head[iv]) ? 'derivative' : 'fluorescence';
      return { kind, wells, columns: { well: head[iw], temperature: head[it], signal: head[iv] }, preamble: ls.slice(0, i).filter((/** @type {string} */ l) => l.trim() !== '') };
    }
    throw new P.ReadError('UNKNOWN_HEADER', 'No header row with a well, a temperature and a melt signal column was found. Well headers accepted: ' + P.HEADERS.well.join(' / ') + '. Temperature headers accepted: ' + P.HEADERS.temperature.join(' / ') + '. Signal headers accepted: ' + P.HEADERS.melt.join(' / ') + '. The accepted words were written from the general shape of such files and not compared with any instrument\'s own file (UNVERIFIED).');
  };

  /** @returns {any} */
  Q.callPeaks = function (/** @type {{temp:number,value:number}[]} */ curve, /** @type {any} */ o) {
    o = o || {};
    const pts = (curve || []).filter(p => p && finite(p.temp) && finite(p.value)).sort((a, b) => a.temp - b.temp);
    if (pts.length < 5) return { error: 'A melt curve needs at least 5 readings; there are ' + pts.length + '.' };
    const kind = o.kind === 'derivative' ? 'derivative' : 'fluorescence', notes = [];
    let d;
    if (kind === 'derivative') d = pts.map(p => p.value);
    else {
      // the negative first derivative -dF/dT by central differences (one-sided at the ends)
      d = pts.map((p, i) => { const a = pts[Math.max(0, i - 1)], b = pts[Math.min(pts.length - 1, i + 1)]; return b.temp === a.temp ? 0 : -(b.value - a.value) / (b.temp - a.temp); });
      notes.push('The signal is fluorescence, so -dF/dT was calculated from it by central differences.');
    }
    const w = o.smooth === undefined ? Q.DEFAULTS.smoothingPoints.value : o.smooth, half = Math.floor(Math.max(1, w) / 2);
    const sm = d.map((_, i) => { let s = 0, c = 0; for (let j = Math.max(0, i - half); j <= Math.min(d.length - 1, i + half); j++) { s += d[j]; c++; } return s / c; });
    const top = Math.max(...sm);
    if (!(top > 0)) return { peaks: [], call: 'none', notes: notes.concat('No rise in the melt signal derivative: no product melting was seen.') };
    const minRel = o.minRelHeight === undefined ? Q.DEFAULTS.minRelHeight.value : o.minRelHeight, peaks = [];
    for (let i = 1; i < sm.length - 1; i++) {
      if (sm[i] > sm[i - 1] && sm[i] >= sm[i + 1] && sm[i] >= minRel * top) {
        // a parabola through the three points around the maximum gives the peak position between readings
        const y0 = sm[i - 1], y1 = sm[i], y2 = sm[i + 1], den = y0 - 2 * y1 + y2, off = den === 0 ? 0 : 0.5 * (y0 - y2) / den;
        const h = pts[i + 1].temp - pts[i].temp, hl = pts[i].temp - pts[i - 1].temp, tm = pts[i].temp + off * (off >= 0 ? h : hl);
        peaks.push({ tm, height: y1, relHeight: y1 / top });
      }
    }
    peaks.sort((a, b) => b.height - a.height);
    const call = peaks.length === 0 ? 'none' : peaks.length === 1 ? 'single' : 'multiple';
    if (call === 'multiple') notes.push('More than one peak: a second product, or a primer dimer at a lower temperature, can look like this; a gel can tell them apart.');
    if (call === 'single') notes.push('One peak is what a single product gives; it does not prove the product is the right one.');
    let matches = null;
    if (finite(o.expectedTm) && peaks.length) { const tol = finite(o.tolerance) ? o.tolerance : Q.DEFAULTS.tmTolerance.value; matches = Math.abs(peaks[0].tm - o.expectedTm) <= tol; notes.push('The tallest peak is ' + (matches ? 'within ' : 'not within ') + tol + ' degrees C of the expected ' + o.expectedTm + '.'); }
    return { peaks, call, matchesExpected: matches, notes, smoothing: w, minRelHeight: minRel };
  };
  return Q;
});
