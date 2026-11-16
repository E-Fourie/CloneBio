// A harness for checking the cell counter against pictures made from scratch, and the chamber arithmetic against a second route (spec W1-06, B12).
// No pictures are downloaded or shipped: a plate is drawn from a seed, so the truth is known exactly and the same seed always gives the same bytes.
//
//   cellvalidate.plate(spec) -> { image: { width, height, data /* RGBA */ }, truth: [{ x, y }], spec }
//       spec: { seed, n, width = 400, height = 300, gap = 40, margin = 25, radius = 11, mode = 'bright' | 'dark', noise = 6, unevenness = 25, pairs = 0 }
//   cellvalidate.score(found, truth, radius) -> { tp, fp, fn, precision, recall, countError }
//   cellvalidate.run(analyse, specs, opts) -> { plates: [...], summary: { meanAbsError, bias, minRecall, minPrecision } }
//       analyse(image) -> { cells: [{ x, y }] }
//   cellvalidate.hemocytometer(counts, chamber, dilution) -> cells per mL by a second route (cubic millimetres)
(function (root, factory) {
  const api = factory();
  if (typeof module === 'object' && module.exports) module.exports = api;
  else (root.CloneBio = root.CloneBio || {}).cellvalidate = api;
})(typeof self !== 'undefined' ? self : this, function () {
  'use strict';
  const V = {};
  const rng = seed => { let s = seed >>> 0; return () => { s = (Math.imul(s, 1664525) + 1013904223) >>> 0; return s / 4294967296; }; };
  const clamp = v => v < 0 ? 0 : v > 255 ? 255 : v;

  V.plate = function (spec) {
    spec = Object.assign({ seed: 1, n: 30, width: 400, height: 300, gap: 40, margin: 25, radius: 11, mode: 'bright', noise: 6, unevenness: 25, pairs: 0 }, spec);
    const r = rng(spec.seed), { width: w, height: h } = spec, truth = [];
    for (let tries = 0; truth.length < spec.n && tries < 50000; tries++) {
      const x = spec.margin + r() * (w - 2 * spec.margin), y = spec.margin + r() * (h - 2 * spec.margin);
      if (truth.every(c => Math.hypot(c.x - x, c.y - y) >= spec.gap)) truth.push({ x, y });
    }
    const data = new Uint8ClampedArray(w * h * 4), noise = rng(spec.seed * 7919 + 13), R = spec.radius;
    for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
      let v = spec.mode === 'dark' ? 200 - spec.unevenness * (x / w) : 20 + spec.unevenness * (x / w);       // a field that is lighter to one side
      v += (noise() - 0.5) * 2 * spec.noise;
      for (const c of truth) {
        const d = Math.hypot(x - c.x, y - c.y);
        if (d < R) { const prof = 180 * Math.exp(-(d * d) / 150) + 30; v += spec.mode === 'dark' ? -prof : prof; }
      }
      const o = (y * w + x) * 4, g = clamp(Math.round(v)); data[o] = g; data[o + 1] = g; data[o + 2] = g; data[o + 3] = 255;
    }
    return { image: { width: w, height: h, data }, truth, spec };
  };

  // one-to-one matching, nearest pairs first, within `radius` pixels
  V.score = function (found, truth, radius) {
    const pairs = [];
    found.forEach((f, i) => truth.forEach((t, j) => { const d = Math.hypot(f.x - t.x, f.y - t.y); if (d <= radius) pairs.push([d, i, j]); }));
    pairs.sort((a, b) => a[0] - b[0]);
    const usedF = new Set(), usedT = new Set(); let tp = 0;
    for (const [, i, j] of pairs) if (!usedF.has(i) && !usedT.has(j)) { usedF.add(i); usedT.add(j); tp++; }
    const fp = found.length - tp, fn = truth.length - tp;
    return { tp, fp, fn, precision: found.length ? tp / found.length : (truth.length ? 0 : 1), recall: truth.length ? tp / truth.length : 1, countError: found.length - truth.length };
  };

  V.run = function (analyse, specs, opts) {
    const radius = (opts && opts.radius) || 6, plates = specs.map(spec => {
      const p = V.plate(spec), res = analyse(p.image), s = V.score(res.cells || [], p.truth, radius);
      return Object.assign({ seed: spec.seed, truth: p.truth.length, found: (res.cells || []).length }, s);
    });
    const n = plates.length || 1;
    return { plates, summary: {
      meanAbsError: plates.reduce((a, p) => a + Math.abs(p.countError), 0) / n,
      bias: plates.reduce((a, p) => a + p.countError, 0) / n,
      minRecall: Math.min.apply(null, plates.map(p => p.recall)), minPrecision: Math.min.apply(null, plates.map(p => p.precision))
    } };
  };

  // The arithmetic written the other way round from cellstats.concentration: the mean count per square, the cells in each cubic millimetre, then 1,000 cubic millimetres per mL.
  // chamber: { sideMm, depthMm }
  V.hemocytometer = function (counts, chamber, dilution) {
    const mean = counts.reduce((a, b) => a + b, 0) / counts.length, mm3 = chamber.sideMm * chamber.sideMm * chamber.depthMm;
    return (mean / mm3) * 1000 * dilution;
  };
  return V;
});
