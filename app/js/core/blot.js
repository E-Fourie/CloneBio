// Blot and gel measurement that can be defended (spec W1-06, B1 to B4). Pure functions, no DOM, no clock.
//
//   blot.provenance(bytes, meta)         the original file, identified by SHA-256
//   blot.createEditLog()                 append-only list of what was done to the picture; refuses edits that would falsify a measurement
//   blot.quantify(raw, w, h, rect, o)    signal in a rectangle of the STORED pixel values, with a chosen, recorded background
//   blot.saturation / linearRange / flagBands / sensitivity / normalise / calibrate / integrity
//
// A rectangle is { x0, y0, x1, y1 }, ends exclusive, in the stored picture's pixels. `raw` is the stored typed array (one value per pixel, grey).
// Display settings (black point, white point, gamma, invert) never reach a measurement: quantify() refuses them by name.
(function (root, factory) {
  const hash = (typeof module === 'object' && module.exports) ? require('./hash.js') : root.CloneBio.hash;
  const api = factory(hash);
  if (typeof module === 'object' && module.exports) module.exports = api;
  else (root.CloneBio = root.CloneBio || {}).blot = api;
})(typeof self !== 'undefined' ? self : this, function (hash) {
  'use strict';
  const B = {};

  /* ---------- B1: the original and the edit log ---------- */
  B.provenance = function (bytes, meta) {
    meta = meta || {};
    const u8 = bytes instanceof Uint8Array ? bytes : new Uint8Array(bytes);
    return Object.freeze({
      name: meta.name || '', bytes: u8.length, sha256: hash.sha256Hex(u8),
      width: meta.width || 0, height: meta.height || 0, bitDepth: meta.bitDepth || 0, channels: meta.channels || 0
    });
  };
  B.verifyOriginal = function (prov, bytes) {
    if (!prov || !prov.sha256) return false;
    const u8 = bytes instanceof Uint8Array ? bytes : new Uint8Array(bytes);
    return u8.length === prov.bytes && hash.sha256Hex(u8) === prov.sha256;
  };

  // What an operation does to the numbers. Anything not listed is refused: a new operation has to be classed before it can be logged.
  const CLASS = {
    display: ['black', 'white', 'gamma', 'invert', 'levels-auto', 'levels-reset', 'zoom', 'colour-map', 'show-saturation'],
    geometry: ['crop', 'rotate90', 'flip'],
    resample: ['straighten', 'resize'],
    analysis: ['detect-lanes', 'detect-bands', 'move-lane', 'move-band', 'add-lane', 'add-band', 'delete-lane', 'delete-band', 'background', 'normalise', 'calibrate', 'size-model', 'revert'],
    forbidden: ['clone', 'erase', 'paint', 'local-brightness', 'local-contrast', 'blur', 'sharpen', 'edit-region', 'edit-measured-region', 'replace-pixels']
  };
  const OPCLASS = {}; for (const k of Object.keys(CLASS)) for (const op of CLASS[k]) OPCLASS[op] = k;
  B.opClass = op => OPCLASS[op] || null;
  B.OPERATIONS = CLASS;

  B.createEditLog = function () {
    const items = [];
    return {
      // `at` is the time stamp, given by the caller; this module reads no clock
      append(op, params, at) {
        const cls = OPCLASS[op];
        if (!cls) throw new Error('Unknown operation "' + op + '": it has to be classed (display, geometry, resample or analysis) before it can be logged.');
        if (cls === 'forbidden') throw new Error('"' + op + '" is not allowed: it would change values in the picture selectively, so any measurement afterwards could not be trusted.');
        const e = Object.freeze({ n: items.length + 1, op, cls, params: JSON.parse(JSON.stringify(params === undefined ? null : params)), at: at === undefined ? null : at });
        items.push(e); return e;
      },
      get length() { return items.length; },
      entries() { return items.slice(); }
    };
  };

  // Plain findings for a person about to publish. `log` is a createEditLog() or an array of entries.
  B.integrity = function (log, display) {
    const es = Array.isArray(log) ? log : log.entries(), d = display || {}, notes = [];
    const resamples = es.filter(e => e.cls === 'resample');
    if (resamples.length) notes.push('The picture was resampled ' + resamples.length + (resamples.length === 1 ? ' time' : ' times') + ' (' + resamples.map(e => e.op).join(', ') + '): pixel values were recomputed by interpolation. Measure on the original where you can.');
    const geo = es.filter(e => e.cls === 'geometry').length;
    if (geo) notes.push(geo + ' geometric step' + (geo === 1 ? '' : 's') + ' (crop, 90 degree turn or flip) moved pixels without changing any value.');
    const disp = es.filter(e => e.cls === 'display').length;
    if (disp) notes.push(disp + ' display change' + (disp === 1 ? '' : 's') + ' (black point, white point, gamma, invert) changed only how the picture looks; they are not in any measurement.');
    const figure = [];
    if (d.black > 0 || (d.white !== undefined && d.white < 1)) figure.push('black point ' + Math.round((d.black || 0) * 100) + '%, white point ' + Math.round((d.white === undefined ? 1 : d.white) * 100) + '%');
    if (d.gamma !== undefined && Math.abs(d.gamma - 1) > 1e-9) figure.push('gamma ' + d.gamma + ' (a nonlinear change: intensities on screen are not proportional to the measured values)');
    if (d.invert) figure.push('inverted');
    const figureNote = figure.length ? 'Display adjusted for the figure: ' + figure.join('; ') + '. Applied to the whole picture; measurements were made on the stored values.' : 'Display not adjusted.';
    return { resampled: resamples.length, geometric: geo, display: disp, forbiddenInLog: es.filter(e => e.cls === 'forbidden').length, notes, figureNote, nonlinearDisplay: d.gamma !== undefined && Math.abs(d.gamma - 1) > 1e-9 };
  };

  /* ---------- helpers over the stored pixels ---------- */
  const DISPLAY_KEYS = ['black', 'white', 'gamma', 'invert', 'levels', 'display', 'blackPoint', 'whitePoint'];
  function refuseDisplay(o) {
    for (const k of DISPLAY_KEYS) if (o && Object.prototype.hasOwnProperty.call(o, k)) throw new Error('"' + k + '" is a display setting and is not accepted by a measurement: quantification reads the stored pixel values only.');
  }
  function checkRect(r, w, h) {
    if (!r || !(r.x1 > r.x0) || !(r.y1 > r.y0) || r.x0 < 0 || r.y0 < 0 || r.x1 > w || r.y1 > h) throw new Error('The rectangle is empty or outside the picture.');
  }
  const median = a => { const t = Float64Array.from(a).sort(); const n = t.length; return n % 2 ? t[n >> 1] : (t[n / 2 - 1] + t[n / 2]) / 2; };
  const inRect = (x, y, r) => x >= r.x0 && x < r.x1 && y >= r.y0 && y < r.y1;
  // the top of the data range: the bit depth given, else 255 for data that never exceeds 255 and 65535 otherwise
  function rangeTop(raw, bitDepth) {
    if (bitDepth > 0) return Math.pow(2, bitDepth) - 1;
    let m = 0; for (let i = 0; i < raw.length; i++) if (raw[i] > m) m = raw[i];
    return m <= 255 ? 255 : 65535;
  }
  // signal at a pixel: bright bands as stored; dark bands on a light field turned round by the top of the range (a fixed constant, not a display setting)
  function sigAt(raw, i, pol, top) { return pol === 'dark' ? top - raw[i] : raw[i]; }

  /* ---------- B3: background methods ---------- */
  B.BACKGROUNDS = [
    { id: 'none', label: 'None' },
    { id: 'constant', label: 'A fixed value' },
    { id: 'ring-median', label: 'Median of a frame round the band' },
    { id: 'lane-percentile', label: 'Low percentile of the lane outside the bands' },
    { id: 'edge-line', label: 'Line between the strips above and below' }
  ];
  // Returns a function row -> background value, plus what was used.
  function backgroundFn(raw, w, h, rect, bg, o) {
    bg = bg || { method: 'none' };
    const pol = o.polarity, top = o.top, others = o.others || [];
    const sig = i => sigAt(raw, i, pol, top);
    switch (bg.method) {
      case 'none': return { at: () => 0, params: {} };
      case 'constant': {
        if (!isFinite(bg.value)) throw new Error('A fixed background needs a value.');
        return { at: () => bg.value, params: { value: bg.value } };
      }
      case 'ring-median': {
        const r = Math.max(1, Math.round(bg.width || 3)), big = { x0: Math.max(0, rect.x0 - r), y0: Math.max(0, rect.y0 - r), x1: Math.min(w, rect.x1 + r), y1: Math.min(h, rect.y1 + r) }, v = [];
        for (let y = big.y0; y < big.y1; y++) for (let x = big.x0; x < big.x1; x++) {
          if (inRect(x, y, rect) || others.some(q => inRect(x, y, q))) continue;
          v.push(sig(y * w + x));
        }
        if (!v.length) throw new Error('There is no room round the band for a background frame.');
        const m = median(v); return { at: () => m, params: { width: r, pixels: v.length } };
      }
      case 'lane-percentile': {
        const lane = bg.lane || o.lane || { x0: rect.x0, x1: rect.x1, y0: 0, y1: h }, q = bg.percentile === undefined ? 10 : bg.percentile, v = [];
        for (let y = Math.max(0, lane.y0); y < Math.min(h, lane.y1); y++) for (let x = Math.max(0, lane.x0); x < Math.min(w, lane.x1); x++) {
          if (inRect(x, y, rect) || others.some(p => inRect(x, y, p))) continue;
          v.push(sig(y * w + x));
        }
        if (!v.length) throw new Error('There is no lane left outside the bands to take a background from.');
        const t = Float64Array.from(v).sort(), m = t[Math.min(t.length - 1, Math.max(0, Math.floor(q / 100 * (t.length - 1))))];
        return { at: () => m, params: { percentile: q, pixels: v.length } };
      }
      case 'edge-line': {
        const s = Math.max(1, Math.round(bg.strip || 3));
        const mean = (ya, yb) => { let t = 0, n = 0; for (let y = Math.max(0, ya); y < Math.min(h, yb); y++) for (let x = rect.x0; x < rect.x1; x++) { t += sig(y * w + x); n++; } return n ? t / n : NaN; };
        let a = mean(rect.y0 - s, rect.y0), b = mean(rect.y1, rect.y1 + s);
        if (isNaN(a) && isNaN(b)) throw new Error('There is no room above or below the band for edge strips.');
        if (isNaN(a)) a = b; if (isNaN(b)) b = a;
        // the line runs between the centres of the two strips (as cut at the picture's edge), so a background that falls in a straight line is found exactly
        const ca = (Math.max(0, rect.y0 - s) + rect.y0) / 2, cb = (rect.y1 + Math.min(h, rect.y1 + s)) / 2;
        return { at: y => cb > ca ? a + (b - a) * ((y + 0.5 - ca) / (cb - ca)) : a, params: { strip: s, above: a, below: b } };
      }
      default: throw new Error('Unknown background method "' + bg.method + '".');
    }
  }

  B.saturation = function (raw, rect, o) {
    o = o || {}; refuseDisplay(o);
    const w = o.width, h = o.height; checkRect(rect, w, h);
    const pol = o.polarity === 'dark' ? 'dark' : 'bright', top = o.level !== undefined ? o.level : rangeTop(raw, o.bitDepth), frac = o.fraction === undefined ? 0.005 : o.fraction;
    let n = 0, cnt = 0, ext = pol === 'dark' ? Infinity : -Infinity;
    for (let y = rect.y0; y < rect.y1; y++) for (let x = rect.x0; x < rect.x1; x++) {
      const v = raw[y * w + x]; cnt++;
      if (pol === 'dark') { if (v <= 0) n++; if (v < ext) ext = v; } else { if (v >= top) n++; if (v > ext) ext = v; }
    }
    const fraction = n / cnt;
    const near = pol === 'dark' ? ext <= 0.05 * top : ext >= 0.95 * top;
    return { end: pol === 'dark' ? 'bottom' : 'top', level: pol === 'dark' ? 0 : top, saturatedPixels: n, pixels: cnt, fraction, saturated: fraction >= frac && n > 0, nearSaturation: near, extreme: ext };
  };

  /* quantify: the number a band is worth, measured on the stored values.
     o: { polarity, bitDepth, background: { method, ... }, others: [rect], lane: rect, provenance, log } */
  B.quantify = function (raw, w, h, rect, o) {
    o = o || {}; refuseDisplay(o); checkRect(rect, w, h);
    const pol = o.polarity === 'dark' ? 'dark' : 'bright', top = rangeTop(raw, o.bitDepth);
    const bg = backgroundFn(raw, w, h, rect, o.background, { polarity: pol, top, others: o.others, lane: o.lane });
    let rawSum = 0, bgSum = 0, n = 0, neg = 0, netSum = 0;
    for (let y = rect.y0; y < rect.y1; y++) {
      const b = bg.at(y);
      for (let x = rect.x0; x < rect.x1; x++) {
        const s = sigAt(raw, y * w + x, pol, top); rawSum += s; bgSum += b; n++;
        if (s - b < 0) neg++; netSum += s - b;
      }
    }
    const sat = B.saturation(raw, rect, { width: w, height: h, polarity: pol, bitDepth: o.bitDepth, level: pol === 'dark' ? undefined : top });
    const flags = []; if (sat.saturated) flags.push('saturated'); else if (sat.nearSaturation) flags.push('near-saturation'); if (neg > 0) flags.push('negative-pixels');
    return {
      rawSum, netSum, pixels: n, meanBackground: bgSum / n, negativePixels: neg, saturation: sat, flags,
      method: (o.background && o.background.method) || 'none', methodParams: bg.params, polarity: pol, rangeTop: top,
      originalSha256: o.provenance ? o.provenance.sha256 : null, logLength: o.log ? o.log.length : null
    };
  };

  // How much does the answer move when the method moves? methods: [{ method, ... }]
  B.sensitivity = function (raw, w, h, rect, ctx, methods, opts) {
    ctx = ctx || {}; opts = opts || {};
    const rows = methods.map(m => {
      try { const r = B.quantify(raw, w, h, rect, Object.assign({}, ctx, { background: m })); return { method: m.method, params: m, net: r.netSum, flags: r.flags }; }
      catch (e) { return { method: m.method, params: m, net: NaN, error: e.message, flags: [] }; }
    });
    const ok = rows.filter(r => isFinite(r.net)), med = ok.length ? median(ok.map(r => r.net)) : NaN;
    rows.forEach(r => { r.ratio = isFinite(r.net) && med > 0 ? r.net / med : NaN; });
    const pos = ok.map(r => r.net).filter(v => v > 0), lo = Math.min.apply(null, ok.map(r => r.net)), hi = Math.max.apply(null, ok.map(r => r.net));
    const spread = ok.length < 2 ? 0 : (lo > 0 ? hi / lo - 1 : Infinity), limit = opts.limit === undefined ? 0.10 : opts.limit;
    return { rows, spread, limit, unstable: spread > limit, positive: pos.length === ok.length };
  };

  /* ---------- B2: the range in which signal follows load ---------- */
  B.linearRange = function (points, o) {
    o = o || {};
    const tol = o.tolerance === undefined ? 0.15 : o.tolerance;
    const p = (points || []).filter(q => q && isFinite(q.load) && isFinite(q.signal) && q.load > 0).sort((a, b) => a.load - b.load);
    if (p.length < 3) return { range: null, reason: 'Three or more dilution points with a positive load are needed.' };
    function fit(a) {
      const n = a.length; let sx = 0, sy = 0, sxx = 0, sxy = 0;
      for (const q of a) { sx += q.load; sy += q.signal; sxx += q.load * q.load; sxy += q.load * q.signal; }
      const d = n * sxx - sx * sx; if (!d) return null;
      const slope = (n * sxy - sx * sy) / d, intercept = (sy - slope * sx) / n;
      let ssr = 0, sst = 0, maxRel = 0; const ym = sy / n;
      for (const q of a) { const f = intercept + slope * q.load; ssr += (q.signal - f) * (q.signal - f); sst += (q.signal - ym) * (q.signal - ym); maxRel = Math.max(maxRel, f > 0 ? Math.abs(q.signal - f) / f : Infinity); }
      return { slope, intercept, r2: sst > 0 ? 1 - ssr / sst : 1, maxRel };
    }
    let best = null;
    for (let len = p.length; len >= 3 && !best; len--) {
      let cand = null;
      for (let s = 0; s + len <= p.length; s++) {
        const a = p.slice(s, s + len), f = fit(a);
        if (f && f.slope > 0 && f.maxRel <= tol && (!cand || f.maxRel < cand.f.maxRel)) cand = { s, a, f };
      }
      if (cand) best = cand;
    }
    if (!best) return { range: null, reason: 'No run of three or more points stays within ' + Math.round(tol * 100) + '% of a straight line.' };
    const a = best.a, f = best.f, first = a[0], last = a[a.length - 1];
    return {
      range: {
        lo: first.load, hi: last.load, signalLo: first.signal, signalHi: last.signal, slope: f.slope, intercept: f.intercept, r2: f.r2, points: a.length, tolerance: tol,
        outside: p.filter(q => q.load < first.load || q.load > last.load).map(q => q.load)
      }
    };
  };
  // mark each measured result against the signal range of the linear stretch
  B.flagBands = function (results, range) {
    return results.map(r => {
      const v = r.netSum !== undefined ? r.netSum : r.signal;
      const flag = !range ? 'unknown' : v < range.signalLo ? 'belowRange' : v > range.signalHi ? 'aboveRange' : 'inRange';
      return Object.assign({}, r, { rangeFlag: flag });
    });
  };

  /* ---------- B4: normalisation and calibrator lanes ---------- */
  // lanes: [{ id, target, control, controlFlags? }]. The control is a loading-control band or the whole-lane total-protein signal.
  B.normalise = function (lanes, o) {
    o = o || {}; const cvLimit = o.cvLimit === undefined ? 0.30 : o.cvLimit, warnings = [];
    const rows = lanes.map(l => {
      const w = [], bad = !(l.control > 0) || !isFinite(l.target) || l.target === undefined;
      if (bad) return { id: l.id, target: l.target, control: l.control, normalised: null, relative: null, reason: !(l.control > 0) ? 'The control is zero, negative or missing, so there is nothing to divide by.' : 'The target is missing.', warnings: w };
      for (const f of (l.controlFlags || [])) w.push('The control in this lane is ' + f + '.');
      return { id: l.id, target: l.target, control: l.control, normalised: l.target / l.control, relative: null, reason: null, warnings: w };
    });
    const ctl = lanes.map(l => l.control).filter(v => v > 0);
    let cv = null;
    if (ctl.length >= 2) { const m = ctl.reduce((a, b) => a + b, 0) / ctl.length, sd = Math.sqrt(ctl.reduce((a, b) => a + (b - m) * (b - m), 0) / (ctl.length - 1)); cv = sd / m; if (cv > cvLimit) warnings.push('The control varies by ' + (cv * 100).toFixed(0) + '% between lanes (limit ' + Math.round(cvLimit * 100) + '%): loading is uneven, or the control is not a steady reference here.'); }
    const refRow = rows.find(r => o.reference !== undefined ? String(r.id) === String(o.reference) : r.normalised !== null) || null;
    if (!refRow || refRow.normalised === null) warnings.push('The reference lane has no usable value, so no relative quantities were calculated.');
    else if (refRow.normalised > 0) { for (const r of rows) if (r.normalised !== null) r.relative = r.normalised / refRow.normalised; }
    else warnings.push('The reference lane value is zero, so no relative quantities were calculated.');
    return { rows, warnings, controlCv: cv, reference: refRow ? refRow.id : null };
  };

  // blots: [{ id, calibratorId, values: [{ id, value }] }]. The factor makes the calibrator lane equal on every blot.
  B.calibrate = function (blots, o) {
    const left = [], out = []; let base = null;
    for (const b of blots) {
      const c = (b.values || []).find(v => String(v.id) === String(b.calibratorId));
      if (!c || !(c.value > 0)) { left.push({ id: b.id, reason: !c ? 'The calibrator lane is not in this blot.' : 'The calibrator value is zero or negative.' }); continue; }
      if (base === null) base = c.value;
      const f = base / c.value;
      out.push({ id: b.id, factor: f, values: b.values.map(v => ({ id: v.id, value: v.value === null || v.value === undefined ? null : v.value * f })) });
    }
    return { blots: out, left, baseline: base };
  };

  B.measurementNote = r => 'Measured on stored pixel values (' + r.polarity + ' bands), background: ' + r.method + (r.originalSha256 ? ', original ' + r.originalSha256.slice(0, 12) : '') + '.';
  return B;
});
