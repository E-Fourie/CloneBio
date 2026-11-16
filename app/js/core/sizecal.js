// Size calibration for gels and blots: a choice of model, the residuals, and a warning when a band lies outside the markers (spec W1-06, B6).
//
//   const f = sizecal.fit([{ rf, size }, ...], 'loglinear' | 'piecewise' | 'polynomial', { degree: 2 })
//     -> { model, predict(rfs) -> [{ size, outside }], residuals: [{ rf, size, fitted, percent }], rms, loo: [{ rf, size, predicted, percent }], looRms, warnings, range: [lo, hi] }
//        or { error }
//   rf is how far down the lane a band ran (0 to 1); size is bp or kDa, larger at the top. All models work on the natural log of the size.
//
// Residual percent = (fitted size / true size - 1) x 100. An interpolating model (piecewise) matches its own markers exactly, so its residuals are zero by
// construction and say nothing about accuracy; `loo` leaves each marker out in turn and predicts it from the rest, which is the honest figure for any model.
(function (root, factory) {
  const api = factory();
  if (typeof module === 'object' && module.exports) module.exports = api;
  else (root.CloneBio = root.CloneBio || {}).sizecal = api;
})(typeof self !== 'undefined' ? self : this, function () {
  'use strict';
  const S = {};
  S.MODELS = [
    { id: 'piecewise', label: 'Piecewise log-linear (between neighbouring markers)', minMarkers: () => 2 },
    { id: 'loglinear', label: 'One log-linear line (least squares)', minMarkers: () => 2 },
    { id: 'polynomial', label: 'Polynomial of log size (degree 2 or 3)', minMarkers: d => (d || 2) + 2 }
  ];

  // least squares polynomial of degree d: y = c0 + c1 u + ... with u = (x - mid) / half, by the normal equations and Gaussian elimination with pivoting
  function polyfit(xs, ys, d) {
    const lo = Math.min.apply(null, xs), hi = Math.max.apply(null, xs), mid = (lo + hi) / 2, half = (hi - lo) / 2 || 1, n = d + 1;
    const A = Array.from({ length: n }, () => new Array(n + 1).fill(0));
    xs.forEach((x, k) => { const u = (x - mid) / half; const pw = [1]; for (let i = 1; i <= 2 * d; i++) pw.push(pw[i - 1] * u);
      for (let i = 0; i < n; i++) { for (let j = 0; j < n; j++) A[i][j] += pw[i + j]; A[i][n] += pw[i] * ys[k]; } });
    for (let c = 0; c < n; c++) {
      let p = c; for (let r = c + 1; r < n; r++) if (Math.abs(A[r][c]) > Math.abs(A[p][c])) p = r;
      if (Math.abs(A[p][c]) < 1e-12) return null;
      [A[c], A[p]] = [A[p], A[c]];
      for (let r = 0; r < n; r++) if (r !== c) { const f = A[r][c] / A[c][c]; for (let k = c; k <= n; k++) A[r][k] -= f * A[c][k]; }
    }
    const co = A.map((row, i) => row[n] / row[i]);
    return { eval: x => { const u = (x - mid) / half; let v = 0; for (let i = n - 1; i >= 0; i--) v = v * u + co[i]; return v; }, deriv: x => { const u = (x - mid) / half; let v = 0; for (let i = n - 1; i >= 1; i--) v = v * u + i * co[i]; return v / half; } };
  }

  function clean(markers) {
    const m = (markers || []).filter(x => x && isFinite(x.rf) && x.size > 0).map(x => ({ rf: x.rf, size: x.size, ls: Math.log(x.size) })).sort((a, b) => a.rf - b.rf);
    return m.filter((x, i) => i === 0 || x.rf - m[i - 1].rf > 1e-6);          // two markers at one place cannot define a slope
  }

  function build(m, model, d) {
    const warnings = [], lo = m[0].rf, hi = m[m.length - 1].rf;
    let f, turn = null;                                              // f: rf -> log size
    if (model === 'piecewise') {
      f = rf => { let i = 0; while (i < m.length - 2 && rf > m[i + 1].rf) i++; const a = m[i], b = m[i + 1]; return a.ls + (rf - a.rf) / (b.rf - a.rf) * (b.ls - a.ls); };
    } else if (model === 'loglinear') {
      const p = polyfit(m.map(x => x.rf), m.map(x => x.ls), 1);
      if (!p) return { error: 'The markers do not define a line.' };
      f = p.eval; if (p.deriv(0) >= 0) warnings.push('wrong-direction');
    } else {
      const p = polyfit(m.map(x => x.rf), m.map(x => x.ls), d);
      if (!p) return { error: 'The markers do not define a polynomial of degree ' + d + '.' };
      f = p.eval;
      // size must fall steadily with distance inside the marker range: find where the slope first changes sign
      if (p.deriv(lo) >= 0) warnings.push('wrong-direction');
      else { for (let k = 1; k <= 400; k++) { const r = lo + (hi - lo) * k / 400; if (p.deriv(r) >= 0) { turn = r; break; } } if (turn !== null) warnings.push('not-monotonic'); }
    }
    const predict = rfs => rfs.map(rf => ({ size: Math.exp(f(rf)), outside: rf < lo - 1e-9 || rf > hi + 1e-9 || (turn !== null && rf >= turn - 1e-9) }));
    return { f, predict, warnings, turn, range: [lo, hi] };
  }

  S.fit = function (markers, model, opts) {
    opts = opts || {}; model = model || 'piecewise';
    const info = S.MODELS.find(x => x.id === model);
    if (!info) return { error: 'Unknown calibration model "' + model + '".' };
    const d = model === 'polynomial' ? (opts.degree === 3 ? 3 : 2) : 1, m = clean(markers), need = info.minMarkers(d);
    if (m.length < need) return { error: 'The ' + model + (model === 'polynomial' ? ' (degree ' + d + ')' : '') + ' model needs at least ' + need + ' markers at different positions; ' + m.length + ' found.' };
    const b = build(m, model, d);
    if (b.error) return b;
    const pct = (fit, size) => (fit / size - 1) * 100;
    const residuals = m.map(x => { const fitted = Math.exp(b.f(x.rf)); return { rf: x.rf, size: x.size, fitted, percent: pct(fitted, x.size) }; });
    const rms = Math.sqrt(residuals.reduce((s, r) => s + r.percent * r.percent, 0) / residuals.length);
    const loo = [];
    m.forEach((x, i) => {
      const rest = m.filter((_, j) => j !== i);
      if (rest.length < need) { loo.push({ rf: x.rf, size: x.size, predicted: null, percent: null }); return; }
      const bb = build(rest, model, d);
      if (bb.error) { loo.push({ rf: x.rf, size: x.size, predicted: null, percent: null }); return; }
      const p = Math.exp(bb.f(x.rf)); loo.push({ rf: x.rf, size: x.size, predicted: p, percent: pct(p, x.size) });
    });
    const ok = loo.filter(l => l.percent !== null), looRms = ok.length ? Math.sqrt(ok.reduce((s, r) => s + r.percent * r.percent, 0) / ok.length) : null;
    const warnings = b.warnings.slice();
    if (model !== 'piecewise' && rms > 10) warnings.push('poor-fit');
    return { model, degree: model === 'polynomial' ? d : undefined, predict: b.predict, residuals, rms, loo, looRms, warnings, range: b.range, turn: b.turn, markers: m.length };
  };

  S.WARNINGS = {
    'not-monotonic': 'The polynomial turns round inside the marker range, so sizes past that point are not reliable. Use fewer terms or another model.',
    'wrong-direction': 'The fitted line says bigger pieces run further: check which end of the lane is the top and the order of the marker sizes.',
    'poor-fit': 'The markers sit more than 10% from the fitted curve on average: another model may suit this gel better, or a marker band is mislabelled.'
  };
  return S;
});
