// Standard curves (Wave 2 slice C, B17.3 to B17.5). Data is made exactly from known parameters, so a good fit must give them back.
const test = require('node:test');
const assert = require('node:assert');
const K = require('../app/js/core/curves.js');
const near = (a, b, tol, msg) => assert.ok(Math.abs(a - b) <= tol * Math.max(1, Math.abs(b)), (msg || '') + ' ' + a + ' vs ' + b);

const xs = [1.5625, 3.125, 6.25, 12.5, 25, 50, 100, 200];            // 2-fold series
const make = (f, x) => x.map(v => ({ x: v, y: f(v) }));

test('B17.3 linear: (0,0.1) (1,0.3) (2,0.5) (3,0.7) is y = 0.1 + 0.2 x with R squared 1', () => {
  const f = K.fit('linear', [{ x: 0, y: 0.1 }, { x: 1, y: 0.3 }, { x: 2, y: 0.5 }, { x: 3, y: 0.7 }]);
  near(f.params.a0, 0.1, 1e-9); near(f.params.a1, 0.2, 1e-9); near(f.r2, 1, 1e-9); assert.strictEqual(f.form, 'y = a0 + a1 x');
});
test('B17.3 linear with noise: least squares by hand', () => {
  // x 1 2 3 4, y 2 4 5 8: xbar 2.5 ybar 4.75 Sxy = (-1.5)(-2.75)+(-.5)(-.75)+(.5)(.25)+(1.5)(3.25) = 4.125+.375+.125+4.875 = 9.5 ; Sxx = 5 ; slope 1.9 ; intercept 4.75 - 4.75 = 0
  const f = K.fit('linear', [{ x: 1, y: 2 }, { x: 2, y: 4 }, { x: 3, y: 5 }, { x: 4, y: 8 }]);
  near(f.params.a1, 1.9, 1e-12); near(f.params.a0, 0, 1e-12);
  // residuals: 2-1.9=.1, 4-3.8=.2, 5-5.7=-.7, 8-7.6=.4 ; rss = .01+.04+.49+.16 = .70
  near(f.rss, 0.7, 1e-12);
});
test('B17.3 quadratic recovers its coefficients', () => {
  const f = K.fit('quadratic', make(x => 0.2 + 0.05 * x - 0.0002 * x * x, [0, 25, 125, 250, 500, 750]));
  near(f.params.a0, 0.2, 1e-6); near(f.params.a1, 0.05, 1e-6); near(f.params.a2, -0.0002, 1e-6); near(f.r2, 1, 1e-9);
});
test('B17.3 four-parameter logistic recovers a = 0.05, b = 1.2, c = 50, d = 2.5', () => {
  const p = { a: 0.05, b: 1.2, c: 50, d: 2.5 }, f = K.fit('4pl', make(x => p.d + (p.a - p.d) / (1 + Math.pow(x / p.c, p.b)), xs));
  assert.strictEqual(f.converged, true);
  for (const k of ['a', 'b', 'c', 'd']) near(f.params[k], p[k], 1e-6, k);
  assert.ok(f.rss < 1e-12);
});
test('B17.3 four-parameter logistic, falling curve (signal drops with concentration)', () => {
  const p = { a: 2, b: 0.9, c: 20, d: 0.1 }, f = K.fit('4pl', make(x => p.d + (p.a - p.d) / (1 + Math.pow(x / p.c, p.b)), xs));
  for (const k of ['a', 'b', 'c', 'd']) near(f.params[k], p[k], 1e-5, k);
});
test('B17.3 five-parameter logistic reproduces its points to 1e-6', () => {
  const p = { a: 0.05, b: 1.4, c: 40, d: 2.6, g: 0.7 }, ys = xs.concat([400, 800]).map(x => p.d + (p.a - p.d) / Math.pow(1 + Math.pow(x / p.c, p.b), p.g));
  const pts = xs.concat([400, 800]).map((x, i) => ({ x, y: ys[i] })), f = K.fit('5pl', pts);
  for (const q of pts) near(K.predict(f, q.x), q.y, 1e-6);
  assert.strictEqual(f.form, 'y = d + (a - d) / (1 + (x / c)^b)^g');
});
test('B17.3 too few points and x of zero are said plainly', () => {
  assert.match(K.fit('4pl', make(x => x, [1, 2, 3, 4])).error, /at least 5 usable points; there are 4/);
  assert.match(K.fit('linear', [{ x: 1, y: 1 }, { x: 2, y: 2 }]).error, /at least 3/);
  const f = K.fit('4pl', [{ x: 0, y: 0.05 }].concat(make(x => 2.5 + (0.05 - 2.5) / (1 + Math.pow(x / 50, 1.2)), xs)));
  assert.deepStrictEqual(f.leftOut.map(l => l.index), [0]); assert.match(f.leftOut[0].why, /above zero/);
  assert.ok(K.fit('cubic', []).error);
  assert.match(K.fit('linear', [{ x: 1, y: 1 }, { x: 1, y: 2 }, { x: 1, y: 3 }]).error, /different concentrations/);
});
test('B17.4 four-parameter with a 0, d 2, c 10, b 1: y is 1 at x 10 and the inverse of 1 is 10', () => {
  const fit = { model: '4pl', params: { a: 0, b: 1, c: 10, d: 2 }, yRange: [0.1, 1.9], xRange: [1, 100] };
  near(K.predict(fit, 10), 1, 1e-12); near(K.inverse(fit, 1).x, 10, 1e-12);
  // y = 0.5: (a-d)/(y-d) = -2/-1.5 = 4/3 ; x = 10 (4/3 - 1) = 3.3333
  near(K.inverse(fit, 0.5).x, 10 / 3, 1e-12);
  const top = K.inverse(fit, 2); assert.strictEqual(top.x, null); assert.strictEqual(top.outside, true); assert.match(top.reason, /asymptote/);
  assert.strictEqual(K.inverse(fit, 5).x, null);
  const ext = K.inverse(fit, 1.95); assert.strictEqual(ext.outside, true); assert.ok(ext.x > 100, 'a signal above the standards is an extrapolation and says so');
});
test('B17.4 five-parameter inverse undoes predict', () => {
  const fit = { model: '5pl', params: { a: 0.05, b: 1.4, c: 40, d: 2.6, g: 0.7 }, yRange: [0, 3], xRange: [1, 800] };
  for (const x of [2, 20, 40, 300]) near(K.inverse(fit, K.predict(fit, x)).x, x, 1e-9);
});
test('B17.4 linear and quadratic inverse; flat line; out of range', () => {
  const lin = K.fit('linear', [{ x: 0, y: 0.1 }, { x: 1, y: 0.3 }, { x: 2, y: 0.5 }, { x: 3, y: 0.7 }]);
  near(K.inverse(lin, 0.4).x, 1.5, 1e-9); assert.strictEqual(K.inverse(lin, 0.4).outside, false); assert.strictEqual(K.inverse(lin, 0.9).outside, true);
  const q = K.fit('quadratic', make(x => 0.2 + 0.05 * x - 0.0002 * x * x, [0, 25, 125, 250, 500, 750]));
  near(K.inverse(q, 0.2 + 0.05 * 300 - 0.0002 * 90000).x, 300, 1e-6);
  assert.strictEqual(K.inverse(q, 100).x, null);
  assert.strictEqual(K.inverse({ model: 'linear', params: { a0: 1, a1: 0 }, yRange: [0, 1], xRange: [0, 1] }, 1).x, null);
});
test('B17.5 quantify: blank subtracted, replicates, dilution, outside flagged', () => {
  // blank wells read 0.05, 0.07 -> 0.06 subtracted.  Standards 0, 1, 2, 3 read 0.16, 0.36, 0.56, 0.76 -> 0.1 + 0.2 x after the blank.
  const r = K.quantify({ model: 'linear', blank: [0.05, 0.07], standards: [0, 1, 2, 3].map((c, i) => ({ conc: c, signal: 0.16 + 0.2 * i })),
    samples: [{ name: 'A', values: [0.46, 0.46], dilution: 10 }, { name: 'B', values: [1.5] }] });
  near(r.blank, 0.06, 1e-12); near(r.fit.params.a1, 0.2, 1e-9);
  const A = r.rows[0]; near(A.concentration, 1.5, 1e-9); assert.strictEqual(A.outside, false); near(A.corrected, 15, 1e-8); near(A.concSd, 0, 1e-9);
  const B = r.rows[1]; assert.strictEqual(B.outside, true); assert.match(B.reason, /outside the standards/);
  assert.match(r.notes[0], /blank/); assert.match(K.quantify({ model: 'linear', standards: [{ conc: 1, signal: 1 }], samples: [] }).error, /at least 3/);
  assert.match(K.quantify({ model: 'linear', standards: [0, 1, 2].map(c => ({ conc: c, signal: c })), samples: [] }).notes[0], /No blank/);
});
