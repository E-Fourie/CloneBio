const test = require('node:test');
const assert = require('node:assert');
const C = require('../app/js/core/cellcount.js');
const { make, score } = require('./lib/cellcount-synth.js');

// The settings the Cell Counter's presets start from, for the four kinds of picture.
const area = d => Math.PI * (d / 2) ** 2;
const PRE = {
  fluor: { mode: 'fluor-green', bg: 50, smooth: 1, minArea: area(6), split: 8, shape: 'loose' },
  dark: { mode: 'dark', bg: 50, smooth: 1, minArea: area(8), split: 8, shape: 'loose' },
  green: { mode: 'green', bg: 80, smooth: 1, minArea: area(14), split: 10, shape: 'normal' },
  clear: { mode: 'clear', bg: 40, smooth: 1, minArea: area(14), split: 10, shape: 'normal' }
};
// the F1 score, precision and recall over a few seeds
function measure(kind, extra, over, seeds) {
  let tp = 0, fp = 0, fn = 0;
  for (const seed of seeds || [1, 2]) {
    const { img, truth } = make(Object.assign({ kind, n: 40, w: 640, h: 480, seed }, extra));
    const s = score(C.analyse(img, Object.assign({}, PRE[kind], over || {})).cells, truth);
    tp += s.tp; fp += s.fp; fn += s.fn;
  }
  const p = tp / Math.max(1, tp + fp), r = tp / Math.max(1, tp + fn);
  return { p, r, f1: 2 * p * r / Math.max(1e-9, p + r) };
}
const KINDS = ['fluor', 'dark', 'green', 'clear'];

test('blurred pictures (out of focus) are counted as well as sharp ones', () => {
  for (const kind of KINDS) for (const blur of [3, 6]) {
    const m = measure(kind, { blur });
    assert.ok(m.f1 >= 0.97, kind + ' blur ' + blur + ': F1 ' + m.f1.toFixed(2));
  }
});

test('noise, uneven light and dim cells do not matter', () => {
  for (const kind of KINDS) {
    for (const extra of [{ noise: 25 }, { vignette: 0.5 }, { dim: 0.6 }]) {
      const m = measure(kind, extra); assert.ok(m.f1 >= 0.97, kind + ' ' + JSON.stringify(extra) + ': F1 ' + m.f1.toFixed(2));
    }
  }
});

test('dust is not counted as cells', () => {
  for (const kind of KINDS) { const m = measure(kind, { dust: 400 }); assert.ok(m.p >= 0.95 && m.r >= 0.9, kind + ' dust: precision ' + m.p.toFixed(2) + ' recall ' + m.r.toFixed(2)); }
});

test('the grid of a counting chamber is not counted, and does not swallow the cells it crosses', () => {
  for (const kind of ['dark', 'clear', 'green']) { const m = measure(kind, { grid: true }); assert.ok(m.f1 >= 0.95, kind + ' grid: F1 ' + m.f1.toFixed(2)); }
});

test('debris and fibres among the cells: green cells are untouched, the others mostly right', () => {
  assert.ok(measure('green', { debris: 30, fibers: 15 }).f1 >= 0.93);
  assert.ok(measure('fluor', { debris: 30, fibers: 15 }).f1 >= 0.6);
  assert.ok(measure('dark', { debris: 30, fibers: 15 }).f1 >= 0.6);
  assert.ok(measure('clear', { debris: 30, fibers: 15 }).f1 >= 0.65);
});

test('a dirty prep: blur, dust, debris, fibres, noise, uneven light and dim cells together', () => {
  const dirty = { blur: 3, dust: 300, debris: 25, fibers: 12, noise: 15, vignette: 0.35, dim: 0.4 };
  assert.ok(measure('green', dirty).f1 >= 0.9);
  assert.ok(measure('fluor', dirty).f1 >= 0.6);
  assert.ok(measure('dark', dirty).f1 >= 0.55);
});

test('a stricter setting leaves out more debris, and does not lose real cells in a clean picture', () => {
  const dirty = { debris: 30, fibers: 15 };
  const loose = measure('fluor', dirty, { shape: 'loose' }), strict = measure('fluor', dirty, { shape: 'strict' });
  assert.ok(strict.p > loose.p, 'precision ' + loose.p.toFixed(2) + ' -> ' + strict.p.toFixed(2));
  for (const kind of KINDS) assert.ok(measure(kind, {}, { shape: 'strict' }).f1 >= 0.99, kind + ' clean, strict');
});

test('broken cells and odd shapes are left out, not counted, and reported with a reason', () => {
  for (const kind of KINDS) {
    let good = 0, goodTruth = 0, badCounted = 0, bad = 0; const why = {};
    for (const seed of [1, 2, 3]) {
      const { img, truth, junk } = make({ kind, n: 40, w: 640, h: 480, seed, broken: 7, odd: 5 });
      const res = C.analyse(img, Object.assign({}, PRE[kind], { shape: 'normal' })), s = score(res.cells, truth);
      good += s.tp; goodTruth += truth.length; bad += junk.length;
      badCounted += res.cells.filter(c => junk.some(j => Math.hypot(j.x - c.x, j.y - c.y) <= j.r)).length;
      for (const r of res.rejected) why[r.reason] = 1;
    }
    assert.ok(good >= goodTruth - 2, kind + ': whole cells counted ' + good + ' of ' + goodTruth);
    assert.ok(badCounted <= 0.25 * bad, kind + ': ' + badCounted + ' of ' + bad + ' broken or odd cells were counted');
    if (kind !== 'clear') assert.ok(why.irregular || why.small, kind + ': a reason is given');
    // with the check off they are all counted
    const { img, junk } = make({ kind, n: 40, w: 640, h: 480, seed: 1, broken: 7, odd: 5 });
    const off = C.analyse(img, Object.assign({}, PRE[kind], { shape: 'off' }));
    assert.ok(off.cells.filter(c => junk.some(j => Math.hypot(j.x - c.x, j.y - c.y) <= j.r)).length >= 0.5 * junk.length, kind + ': counted when the check is off');
  }
});

test('a clear cell with a gap in its membrane is not counted', () => {
  const { img, truth, junk } = make({ kind: 'clear', n: 40, w: 640, h: 480, seed: 2, broken: 8 });
  const res = C.analyse(img, PRE.clear);
  assert.strictEqual(junk.length, 8);
  assert.ok(res.cells.filter(c => junk.some(j => Math.hypot(j.x - c.x, j.y - c.y) <= j.r)).length <= 1, 'broken ones counted');
  assert.ok(score(res.cells, truth).tp >= truth.length - 1, 'the whole ones are all counted');
});

test('cells that touch are still split into whole cells, and a lopsided blob is not split into two good ones', () => {
  const m = measure('fluor', { pairs: 12 }); assert.ok(m.f1 >= 0.97, 'pairs: F1 ' + m.f1.toFixed(2));
  const odd = make({ kind: 'green', n: 40, w: 640, h: 480, seed: 5, odd: 8, broken: 8 });
  const res = C.analyse(odd.img, PRE.green), counted = res.cells.length;
  assert.ok(counted <= odd.truth.length + 3, 'counted ' + counted + ' for ' + odd.truth.length + ' whole cells');
});
