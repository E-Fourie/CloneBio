// B12: the validation harness, the counter scored on synthetic plates, and the chamber arithmetic by a second route. Spec W1-06 R-B12.1 to R-B12.5.
const test = require('node:test');
const assert = require('node:assert');
const V = require('./lib/cellvalidate.js');
const CS = require('../app/js/core/cellstats.js');
const C = require('../app/js/core/cellcount.js');

test('R-B12.1 a plate is the same bytes for the same seed, different for another, and its cells keep their gap', () => {
  const a = V.plate({ seed: 5, n: 20 }), b = V.plate({ seed: 5, n: 20 }), c = V.plate({ seed: 6, n: 20 });
  assert.deepStrictEqual(Array.from(a.image.data), Array.from(b.image.data));
  assert.notDeepStrictEqual(Array.from(a.image.data.slice(0, 4000)), Array.from(c.image.data.slice(0, 4000)));
  assert.strictEqual(a.truth.length, 20);
  for (let i = 0; i < 20; i++) for (let j = i + 1; j < 20; j++) assert.ok(Math.hypot(a.truth[i].x - a.truth[j].x, a.truth[i].y - a.truth[j].y) >= 40);
  assert.strictEqual(a.image.data.length, 400 * 300 * 4);
});

test('R-B12.2 scoring matches one to one: 3 true cells, 3 found (2 right, 1 stray) is tp 2, fp 1, fn 1', () => {
  const truth = [{ x: 10, y: 10 }, { x: 50, y: 50 }, { x: 90, y: 90 }], found = [{ x: 11, y: 10 }, { x: 52, y: 50 }, { x: 200, y: 200 }];
  const s = V.score(found, truth, 6);
  assert.deepStrictEqual([s.tp, s.fp, s.fn, s.countError], [2, 1, 1, 0]);
  assert.ok(Math.abs(s.precision - 2 / 3) < 1e-12 && Math.abs(s.recall - 2 / 3) < 1e-12);
  // two found cells near one true cell: only one can match it
  const dup = V.score([{ x: 10, y: 10 }, { x: 11, y: 10 }], [{ x: 10, y: 10 }], 6);
  assert.deepStrictEqual([dup.tp, dup.fp, dup.fn], [1, 1, 0]);
  // nothing found, nothing there
  assert.deepStrictEqual(V.score([], [], 6), { tp: 0, fp: 0, fn: 0, precision: 1, recall: 1, countError: 0 });
  assert.strictEqual(V.score([{ x: 1, y: 1 }], [], 6).precision, 0);
});

test('R-B12.3 run scores a counter and reports the summary (a counter that finds nothing has recall 0; a perfect one has error 0)', () => {
  const specs = [{ seed: 1, n: 10 }, { seed: 2, n: 12 }];
  const none = V.run(() => ({ cells: [] }), specs);
  assert.strictEqual(none.summary.minRecall, 0); assert.strictEqual(none.summary.bias, -11); assert.strictEqual(none.summary.meanAbsError, 11);
  let i = 0;                                                    // run() calls the counter once per plate, in order: this one answers with the truth
  const perfect = V.run(() => ({ cells: V.plate(specs[i++]).truth }), specs);
  assert.deepStrictEqual([perfect.summary.meanAbsError, perfect.summary.bias, perfect.summary.minRecall, perfect.summary.minPrecision], [0, 0, 1, 1]);
});

test('R-B12.4 the shipped counter reaches its floor on clean plates (recall and precision at least 0.95) and noisy plates (at least 0.85)', () => {
  const analyse = img => C.analyse(img, { mode: 'fluor-gray', minArea: 30 });
  const clean = V.run(analyse, [1, 2, 3, 4, 5].map(seed => ({ seed, n: 30, noise: 6 })));
  assert.ok(clean.summary.minRecall >= 0.95 && clean.summary.minPrecision >= 0.95, JSON.stringify(clean.summary));
  const noisy = V.run(analyse, [11, 12, 13].map(seed => ({ seed, n: 30, noise: 22, unevenness: 60 })));
  assert.ok(noisy.summary.minRecall >= 0.85 && noisy.summary.minPrecision >= 0.85, JSON.stringify(noisy.summary));
  const dark = V.run(img => C.analyse(img, { mode: 'dark', minArea: 30 }), [21, 22].map(seed => ({ seed, n: 25, mode: 'dark' })));
  assert.ok(dark.summary.minRecall >= 0.95 && dark.summary.minPrecision >= 0.95, JSON.stringify(dark.summary));
});

test('R-B12.5 the second route agrees with cellstats.concentration; 100 cells in one large square at dilution 1 is 1.0e6 per mL', () => {
  assert.strictEqual(V.hemocytometer([100], { sideMm: 1, depthMm: 0.1 }, 1), 1e6);
  const cases = [
    { counts: [100], chamber: 'neubauer', dilution: 1 }, { counts: [87, 93, 101, 79], chamber: 'neubauer', dilution: 2 },
    { counts: [12, 15, 9, 14, 11], chamber: 'neubauer-s', dilution: 10 }, { counts: [210, 190], chamber: 'fuchs', dilution: 1.5 },
    { counts: [0, 0, 1], chamber: 'neubauer', dilution: 1 }, { counts: [333], chamber: 'neubauer', dilution: 100 }
  ];
  for (const c of cases) {
    const ch = CS.chamber(c.chamber), total = c.counts.reduce((a, b) => a + b, 0);
    const a = V.hemocytometer(c.counts, ch, c.dilution), b = CS.concentration({ count: total, squares: c.counts.length, dilution: c.dilution, chamber: c.chamber }).perMl;
    assert.ok(Math.abs(a - b) <= 1e-12 * Math.max(1, Math.abs(a)), JSON.stringify(c) + ': ' + a + ' vs ' + b);
  }
  // hand check: 4 squares of 87, 93, 101 and 79 (mean 90) at dilution 2 is 90 / 0.1 mm3 x 1000 x 2 = 1.8e6
  assert.ok(Math.abs(V.hemocytometer([87, 93, 101, 79], { sideMm: 1, depthMm: 0.1 }, 2) - 1.8e6) < 1e-6);
});
