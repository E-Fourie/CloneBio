// B6: size calibration models, residuals, extrapolation. Spec W1-06 R-B6.1 to R-B6.6.
const test = require('node:test');
const assert = require('node:assert');
const S = require('../app/js/core/sizecal.js');
const G = require('../app/js/core/gel-image.js');

// Worked example: markers 1000, 100 and 10 at positions 0.2, 0.5 and 0.8 lie on one straight line of log size (a factor of 10 for every 0.3 of the lane).
const EXACT = [{ rf: 0.2, size: 1000 }, { rf: 0.5, size: 100 }, { rf: 0.8, size: 10 }];

test('R-B6.6 markers on an exact log-linear line have zero residuals under loglinear and piecewise', () => {
  for (const model of ['loglinear', 'piecewise']) {
    const f = S.fit(EXACT, model);
    assert.ok(f.rms < 1e-9, model + ' rms ' + f.rms);
    f.residuals.forEach(r => assert.ok(Math.abs(r.percent) < 1e-9));
    const mid = f.predict([0.35, 0.65]);
    assert.ok(Math.abs(mid[0].size - Math.sqrt(1000 * 100)) < 1e-6, 'halfway between 1000 and 100 is sqrt(100000) = 316.2: ' + mid[0].size);
    assert.ok(Math.abs(mid[1].size - Math.sqrt(100 * 10)) < 1e-6);
    assert.ok(!mid[0].outside && !mid[1].outside);
  }
});

test('R-B6.5 piecewise gives the same sizes as the existing interpolation', () => {
  const markers = [{ rf: 0.1, size: 250 }, { rf: 0.25, size: 100 }, { rf: 0.4, size: 55 }, { rf: 0.7, size: 15 }, { rf: 0.9, size: 10 }];
  const rfs = [0.05, 0.1, 0.18, 0.3, 0.55, 0.8, 0.95], old = G.sizeFromMarkers(markers, rfs), nu = S.fit(markers, 'piecewise').predict(rfs);
  rfs.forEach((_, i) => { assert.ok(Math.abs(old[i].size - nu[i].size) < 1e-9 * old[i].size, 'at ' + rfs[i]); assert.strictEqual(old[i].outside, nu[i].outside); });
});

test('R-B6.3 piecewise matches its own markers exactly; the leave-one-out figures do not', () => {
  const noisy = [{ rf: 0.1, size: 250 }, { rf: 0.25, size: 100 }, { rf: 0.4, size: 55 }, { rf: 0.7, size: 15 }, { rf: 0.9, size: 10 }];
  const f = S.fit(noisy, 'piecewise');
  assert.ok(f.rms < 1e-9);
  assert.ok(f.looRms > 1, 'predicting a left-out marker is not exact: ' + f.looRms);
  assert.strictEqual(f.loo.length, 5);
  // the two end markers have no neighbour on one side: they are predicted by carrying the last stretch on, and that is what the figure shows
  assert.ok(Number.isFinite(f.loo[0].percent) && Number.isFinite(f.loo[4].percent));
});

test('R-B6.3 loglinear residuals are in per cent: markers 100, 40, 10 at 0, 0.5, 1 give a fitted middle of cbrt(100 x 40 x 10) = 34.20, which is -14.5% of 40', () => {
  // equally spaced points: the least squares line through (0, ln100), (0.5, ln40), (1, ln10) passes through the mean of the three logs at the middle
  const f = S.fit([{ rf: 0, size: 100 }, { rf: 0.5, size: 40 }, { rf: 1, size: 10 }], 'loglinear');
  assert.ok(Math.abs(f.residuals[1].fitted - Math.cbrt(40000)) < 1e-9, String(f.residuals[1].fitted));
  assert.ok(Math.abs(f.residuals[1].percent - (Math.cbrt(40000) / 40 - 1) * 100) < 1e-9);
  assert.ok(Math.abs(f.residuals[1].percent + 14.50) < 0.01);
  const logsum = f.residuals.reduce((s, r) => s + Math.log(r.fitted / r.size), 0);
  assert.ok(Math.abs(logsum) < 1e-9, 'least squares residuals in log size sum to zero: ' + logsum);
});

test('R-B6.1 and R-B6.2 a polynomial needs degree + 2 markers; exact quadratic data fits to zero residual and zero leave-one-out error', () => {
  const quad = rf => Math.exp(7 - 4 * rf + 2 * rf * rf);
  const m5 = [0.1, 0.3, 0.5, 0.7, 0.9].map(rf => ({ rf, size: quad(rf) }));
  const f = S.fit(m5, 'polynomial', { degree: 2 });
  assert.ok(f.rms < 1e-7, 'rms ' + f.rms); assert.ok(f.looRms < 1e-6, 'loo ' + f.looRms);
  assert.ok(Math.abs(f.predict([0.4])[0].size / quad(0.4) - 1) < 1e-9);
  // a straight line misses the curve
  assert.ok(S.fit(m5, 'loglinear').rms > 0.5);
  const need = S.fit(m5.slice(0, 3), 'polynomial', { degree: 2 });
  assert.match(need.error, /needs at least 4 markers/);
  assert.match(S.fit(m5.slice(0, 4), 'polynomial', { degree: 3 }).error, /at least 5/);
  assert.match(S.fit([{ rf: 0.2, size: 10 }], 'loglinear').error, /at least 2/);
  assert.match(S.fit(EXACT, 'cubic-magic').error, /Unknown/);
  assert.match(S.fit([{ rf: 0.2, size: 10 }, { rf: 0.2, size: 20 }, { rf: 0.5, size: 5 }].slice(0, 2), 'piecewise').error, /at least 2/, 'two markers at one place are one marker');
});

test('R-B6.4 outside the markers is flagged, for every model', () => {
  for (const model of ['piecewise', 'loglinear']) {
    const p = S.fit(EXACT, model).predict([0.1, 0.2, 0.8, 0.9]);
    assert.deepStrictEqual(p.map(x => x.outside), [true, false, false, true], model);
  }
  const quad = rf => Math.exp(7 - 4 * rf + 2 * rf * rf);
  const poly = S.fit([0.1, 0.3, 0.5, 0.7, 0.9].map(rf => ({ rf, size: quad(rf) })), 'polynomial').predict([0.05, 0.5, 0.95]);
  assert.deepStrictEqual(poly.map(x => x.outside), [true, false, true]);
});

test('R-B6.4 a polynomial that turns round inside the marker range warns, and sizes past the turn are outside', () => {
  // ln size = 6 - 10 rf + 12 rf^2 has slope -10 + 24 rf: it turns round at rf = 0.4167
  const ls = rf => 6 - 10 * rf + 12 * rf * rf, m = [0.1, 0.3, 0.5, 0.7, 0.9].map(rf => ({ rf, size: Math.exp(ls(rf)) }));
  const f = S.fit(m, 'polynomial', { degree: 2 });
  assert.ok(f.warnings.includes('not-monotonic'));
  assert.ok(Math.abs(f.turn - 0.4167) < 0.003, 'turn ' + f.turn);
  const p = f.predict([0.3, 0.6]);
  assert.ok(!p[0].outside && p[1].outside);
  assert.ok(S.WARNINGS['not-monotonic']);
});

test('R-B6.4 a fit that says bigger pieces run further is warned about', () => {
  const f = S.fit([{ rf: 0.2, size: 10 }, { rf: 0.5, size: 100 }, { rf: 0.8, size: 1000 }], 'loglinear');
  assert.ok(f.warnings.includes('wrong-direction'));
});
