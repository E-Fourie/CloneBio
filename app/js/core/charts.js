// @ts-check
// Charts for papers (Wave 3 slice D, B21): a dot plot that draws every individual point with the mean and an interval, and a curve plot that draws every
// point with a fitted curve. Both are scenes (core/scene.js), so SVG and PDF come from the same drawing and every label is real text.
//
//   const C = CloneBio.charts;
//   C.niceTicks(min, max, count)         -> { ticks: [numbers], min, max, step }   steps of 1, 2 or 5 times a power of ten (the usual "nice numbers" rule)
//   C.dotPlot({ title, yLabel, groups: [{ name, values }], interval: 'ci' | 'sd' | 'sem' | 'none', level, width, height }) -> scene
//   C.curvePlot({ title, xLabel, yLabel, points: [{ x, y, group? }], curve: (x) => y, band: (x) => [lo, hi], logX, width, height, notes: [text] }) -> scene
//   C.tickLabel(v)                       the text of a tick (always a decimal point, so a figure reads the same on every computer)
//
// There is no bar-of-the-mean chart here on purpose: a bar hides how many points there are and how they spread. Every value given is drawn as a circle
// (a test counts them). Points that would overlap are spread sideways in a fixed pattern (no random numbers), so the same data always give the same figure.
// The interval is the confidence interval of the mean from Student's t (repstats.js), the standard deviation or the standard error, and the plot says which
// in its legend line; with one value in a group no interval is drawn and the legend says so.
(/** @param {any} root @param {Function} factory */ function (root, factory) {
  const load = (/** @type {string} */ n) => ((typeof module === 'object' && module.exports) ? require('./' + n + '.js') : root.CloneBio[n]);
  const api = factory(load('repstats'));
  if (typeof module === 'object' && module.exports) module.exports = api;
  // @ts-ignore the UMD attach line builds the namespace object on first use
  else (root.CloneBio = root.CloneBio || {}).charts = api;
})(typeof self !== 'undefined' ? self : this, function (/** @type {any} */ rs) {
  'use strict';
  /** @type {any} */
  const C = {};
  const INK = '#1c2430', MUTED = '#5d6877', LINE = '#98a2b0', DOT = '#2f6fb0', ACCENT = '#b5482a';
  const PALETTE = ['#2f6fb0', '#b5482a', '#3f7d3a', '#7a4fa0', '#a07a1c', '#2a8a8a'];

  C.tickLabel = function (/** @type {number} */ v) {
    if (v === 0) return '0';
    const a = Math.abs(v);
    return a >= 1e6 || a < 1e-3 ? Number(v.toPrecision(3)).toExponential().replace('e+', 'e') : String(Number(v.toPrecision(6)));
  };
  C.niceTicks = function (/** @type {number} */ min, /** @type {number} */ max, /** @type {number} */ count) {
    count = count || 5;
    if (!(max > min)) { const c = min || 1; min = c - Math.abs(c) * 0.5; max = c + Math.abs(c) * 0.5; if (min === max) { min -= 1; max += 1; } }
    const raw = (max - min) / count, pow = Math.pow(10, Math.floor(Math.log10(raw))), f = raw / pow;
    const step = (f <= 1 ? 1 : f <= 2 ? 2 : f <= 5 ? 5 : 10) * pow;
    const lo = Math.floor(min / step + 1e-9) * step, hi = Math.ceil(max / step - 1e-9) * step, ticks = [];
    for (let v = lo; v <= hi + step * 1e-9; v += step) ticks.push(Number(v.toPrecision(12)));
    return { ticks, min: ticks[0], max: ticks[ticks.length - 1], step };
  };

  /** the frame: title, axes, y ticks; returns the mapping functions */
  function frame(/** @type {any} */ o, /** @type {any[]} */ items, /** @type {{min:number,max:number}} */ yr, /** @type {any} */ xAxis) {
    const W = o.width || 480, H = o.height || 340, L = 64, R = 22, T = o.title ? 40 : 20, B = 62;
    const yt = C.niceTicks(yr.min, yr.max, 5), px0 = L, px1 = W - R, py0 = H - B, py1 = T;
    const Y = (/** @type {number} */ v) => py0 - (v - yt.min) / (yt.max - yt.min) * (py0 - py1);
    if (o.title) items.push({ t: 'text', x: W / 2, y: 22, s: o.title, size: 14, bold: true, anchor: 'middle', fill: INK });
    items.push({ t: 'line', x1: px0, y1: py1, x2: px0, y2: py0, stroke: INK, sw: 1 }, { t: 'line', x1: px0, y1: py0, x2: px1, y2: py0, stroke: INK, sw: 1 });
    for (const v of yt.ticks) {
      items.push({ t: 'line', x1: px0 - 4, y1: Y(v), x2: px0, y2: Y(v), stroke: INK, sw: 1 }, { t: 'line', x1: px0, y1: Y(v), x2: px1, y2: Y(v), stroke: '#e3e7ec', sw: 0.6 });
      items.push({ t: 'text', x: px0 - 8, y: Y(v) + 4, s: C.tickLabel(v), size: 11, anchor: 'end', fill: INK });
    }
    if (o.yLabel) items.push({ t: 'text', x: 16, y: (py0 + py1) / 2, s: o.yLabel, size: 12, anchor: 'middle', fill: INK, rotate: -90 });
    if (xAxis) xAxis(px0, px1, py0);
    return { W, H, px0, px1, py0, py1, Y, yt };
  }
  const extent = (/** @type {number[]} */ vals) => { let lo = Infinity, hi = -Infinity; for (const v of vals) { if (v < lo) lo = v; if (v > hi) hi = v; } return { lo, hi }; };

  /** @returns {any} */
  C.dotPlot = function (/** @type {any} */ o) {
    const groups = (o.groups || []).map((/** @type {any} */ g) => ({ name: String(g.name), values: (g.values || []).filter((/** @type {any} */ v) => typeof v === 'number' && Number.isFinite(v)) }));
    const kind = o.interval || 'ci', level = o.level || 0.95, items = /** @type {any[]} */ ([]);
    const stats = groups.map((/** @type {any} */ g) => {
      const s = rs.summarise(g.values, { level });
      let half = null;
      if (s.n >= 2 && kind !== 'none') half = kind === 'sd' ? s.sd : kind === 'sem' ? s.sem : (s.ci ? (s.ci.hi - s.ci.lo) / 2 : null);
      return { s, half };
    });
    const all = [];
    groups.forEach((/** @type {any} */ g, /** @type {number} */ i) => { for (const v of g.values) all.push(v); const st = stats[i]; if (st.half !== null) { all.push(st.s.mean - st.half, st.s.mean + st.half); } });
    if (!all.length) return { width: o.width || 480, height: o.height || 340, title: o.title || 'Dot plot', description: 'A dot plot with no values.', items: [{ t: 'text', x: 20, y: 40, s: 'No values to plot.', size: 13, fill: INK }] };
    const e = extent(all), pad = (e.hi - e.lo || Math.abs(e.hi) || 1) * 0.08;
    const ng = groups.length;
    const fr = frame(o, items, { min: e.lo - pad, max: e.hi + pad }, null);
    const slot = (fr.px1 - fr.px0) / Math.max(1, ng), r = 4.5, step = 2 * r + 1.5;
    groups.forEach((/** @type {any} */ g, /** @type {number} */ gi) => {
      const cx = fr.px0 + slot * (gi + 0.5), col = PALETTE[gi % PALETTE.length];
      // spread points that fall in the same pixel row of height 2r sideways, in a fixed order
      const sorted = g.values.slice().sort((/** @type {number} */ a, /** @type {number} */ b) => a - b), rowsOf = /** @type {Map<number, number[]>} */ (new Map());
      for (const v of sorted) { const k = Math.round(fr.Y(v) / (2 * r)); (rowsOf.get(k) || rowsOf.set(k, []).get(k) || []).push(v); }
      for (const vs of rowsOf.values()) vs.forEach((v, j) => { const off = (j - (vs.length - 1) / 2) * step; items.push({ t: 'circle', cx: cx - slot * 0.18 + off, cy: fr.Y(v), r, fill: col, stroke: '#ffffff', sw: 0.8, opacity: 0.9 }); });
      const st = stats[gi];
      if (st.s.mean !== null) {
        const mx = cx + slot * 0.18, m = fr.Y(st.s.mean);
        items.push({ t: 'line', x1: mx - 14, y1: m, x2: mx + 14, y2: m, stroke: INK, sw: 2 });
        if (st.half !== null) { const a = fr.Y(st.s.mean - st.half), b = fr.Y(st.s.mean + st.half); items.push({ t: 'line', x1: mx, y1: a, x2: mx, y2: b, stroke: INK, sw: 1.4 }, { t: 'line', x1: mx - 7, y1: a, x2: mx + 7, y2: a, stroke: INK, sw: 1.4 }, { t: 'line', x1: mx - 7, y1: b, x2: mx + 7, y2: b, stroke: INK, sw: 1.4 }); }
      }
      items.push({ t: 'text', x: cx, y: fr.py0 + 18, s: g.name, size: 12, anchor: 'middle', fill: INK }, { t: 'text', x: cx, y: fr.py0 + 32, s: 'n = ' + g.values.length, size: 10.5, anchor: 'middle', fill: MUTED });
    });
    const what = kind === 'none' ? 'no interval' : kind === 'sd' ? 'the standard deviation' : kind === 'sem' ? 'the standard error of the mean' : 'the ' + Math.round(level * 100) + '% confidence interval of the mean (Student t)';
    const legend = 'Every value is a dot. Line: mean. Bar: ' + what + (stats.some((/** @type {any} */ x) => x.s.n === 1) ? '; a group of one has none' : '') + '.';
    items.push({ t: 'text', x: fr.px0, y: fr.H - 8, s: legend, size: 10, fill: MUTED });
    const total = groups.reduce((/** @type {number} */ a, /** @type {any} */ g) => a + g.values.length, 0);
    return { width: fr.W, height: fr.H, title: o.title || 'Dot plot', description: 'Dot plot of ' + total + ' values in ' + ng + ' group' + (ng === 1 ? '' : 's') + ' with the mean and ' + what + ': ' + groups.map((/** @type {any} */ g) => g.name + ' (n = ' + g.values.length + ')').join(', ') + '.', items };
  };

  /** @returns {any} */
  C.curvePlot = function (/** @type {any} */ o) {
    const pts = (o.points || []).filter((/** @type {any} */ p) => p && Number.isFinite(p.x) && Number.isFinite(p.y) && (!o.logX || p.x > 0)), items = /** @type {any[]} */ ([]);
    const dropped = (o.points || []).length - pts.length;
    if (!pts.length) return { width: o.width || 480, height: o.height || 340, title: o.title || 'Curve', description: 'A curve plot with no points.', items: [{ t: 'text', x: 20, y: 40, s: 'No points to plot.', size: 13, fill: INK }] };
    const xs = pts.map((/** @type {any} */ p) => p.x), ex = extent(xs);
    const N = 160, cx = [];
    const xmin = ex.lo, xmax = ex.hi === ex.lo ? ex.lo + 1 : ex.hi, xpad = o.logX ? 0 : (xmax - xmin) * 0.04;
    const lo = o.logX ? Math.log10(xmin) : xmin - xpad, hi = o.logX ? Math.log10(xmax) : xmax + xpad;
    for (let i = 0; i <= N; i++) { const u = lo + (hi - lo) * i / N; cx.push(o.logX ? Math.pow(10, u) : u); }
    const curve = typeof o.curve === 'function' ? cx.map((/** @type {number} */ x) => ({ x, y: o.curve(x) })).filter((/** @type {any} */ p) => Number.isFinite(p.y)) : [];
    const band = typeof o.band === 'function' ? cx.map((/** @type {number} */ x) => { const b = o.band(x); return b && Number.isFinite(b[0]) && Number.isFinite(b[1]) ? { x, lo: b[0], hi: b[1] } : null; }).filter(Boolean) : [];
    const ys = pts.map((/** @type {any} */ p) => p.y).concat(curve.map((/** @type {any} */ p) => p.y), band.flatMap((/** @type {any} */ b) => [b.lo, b.hi])), ey = extent(ys), ypad = (ey.hi - ey.lo || 1) * 0.06;
    /** @type {any} */ let X = null;
    const fr = frame(o, items, { min: ey.lo - ypad, max: ey.hi + ypad }, (/** @type {number} */ px0, /** @type {number} */ px1, /** @type {number} */ py0) => {
      X = (/** @type {number} */ v) => px0 + ((o.logX ? Math.log10(v) : v) - lo) / (hi - lo) * (px1 - px0);
      let ticks;
      if (o.logX) { ticks = []; for (let k = Math.ceil(lo - 1e-9); k <= Math.floor(hi + 1e-9); k++) ticks.push(Math.pow(10, k)); if (ticks.length < 2) ticks = [xmin, xmax]; }
      else ticks = C.niceTicks(lo, hi, 6).ticks.filter((/** @type {number} */ v) => v >= lo - 1e-9 && v <= hi + 1e-9);
      for (const v of ticks) { items.push({ t: 'line', x1: X(v), y1: py0, x2: X(v), y2: py0 + 4, stroke: INK, sw: 1 }, { t: 'text', x: X(v), y: py0 + 17, s: C.tickLabel(v), size: 11, anchor: 'middle', fill: INK }); }
      if (o.xLabel) items.push({ t: 'text', x: (px0 + px1) / 2, y: py0 + 36, s: o.xLabel + (o.logX ? ' (log scale)' : ''), size: 12, anchor: 'middle', fill: INK });
    });
    if (band.length) {
      const d = [['M', X(band[0].x), fr.Y(band[0].hi)]]; for (const b of band) d.push(['L', X(b.x), fr.Y(b.hi)]); for (let i = band.length - 1; i >= 0; i--) d.push(['L', X(band[i].x), fr.Y(band[i].lo)]); d.push(['Z']);
      items.push({ t: 'path', d, fill: ACCENT, opacity: 0.15, stroke: 'none', title: 'confidence band' });
    }
    if (curve.length > 1) items.push({ t: 'path', d: curve.map((/** @type {any} */ p, /** @type {number} */ i) => [i ? 'L' : 'M', X(p.x), fr.Y(p.y)]), fill: 'none', stroke: ACCENT, sw: 1.8, title: 'fitted curve' });
    const groupsSeen = [...new Set(pts.map((/** @type {any} */ p) => p.group === undefined ? '' : String(p.group)))];
    for (const p of pts) items.push({ t: 'circle', cx: X(p.x), cy: fr.Y(p.y), r: 4, fill: PALETTE[groupsSeen.indexOf(p.group === undefined ? '' : String(p.group)) % PALETTE.length] || DOT, stroke: '#ffffff', sw: 0.8, opacity: 0.92 });
    let y = fr.H - 8;
    items.push({ t: 'text', x: fr.px0, y, s: 'Every measured point is drawn' + (curve.length ? '; line: the fitted curve' : '') + (band.length ? '; band: its confidence band' : '') + '.', size: 10, fill: MUTED }); y += 13;
    for (const n of o.notes || []) { items.push({ t: 'text', x: fr.px0, y, s: String(n), size: 10, fill: MUTED }); y += 13; }
    return { width: fr.W, height: fr.H + 13 * ((o.notes || []).length), title: o.title || 'Curve', description: 'Plot of ' + pts.length + ' points' + (dropped ? ' (' + dropped + ' not drawn: not numbers' + (o.logX ? ' or not above zero' : '') + ')' : '') + (curve.length ? ' with a fitted curve' : '') + (band.length ? ' and its confidence band' : '') + '.', items };
  };
  return C;
});
