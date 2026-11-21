// B7: ladder library with a source field, user ladders, and band identification. Spec W1-06 R-B7.1 to R-B7.5.
// No ladder sizes are invented here: the library is the one the program already had, and every entry says UNVERIFIED.
const test = require('node:test');
const assert = require('node:assert');
const Ld = require('../app/js/core/ladders.js');

test('R-B7.1 every library entry is well formed, and none is marked verified without a source', () => {
  const lib = Ld.library();
  assert.ok(lib.length >= 10, 'the lists the program already had are all there: ' + lib.length);
  for (const e of lib) {
    assert.deepStrictEqual(Ld.problems(e), [], e.id);
    if (e.verified) assert.ok(typeof e.source === 'string' && e.source.trim(), e.id + ' is marked verified with no source');
    else assert.match(e.note, /^UNVERIFIED/, e.id + ' should say UNVERIFIED');
  }
  assert.ok(new Set(lib.map(e => e.id)).size === lib.length, 'ids are unique');
  // exactly these were compared with the maker's sheet (2026-11-18): this fails the day someone flips a flag without recording where, and it fails the day a source is added without updating this list
  assert.deepStrictEqual(lib.filter(e => e.verified).map(e => e.id), ['invitrogen-1kb-plus', 'neb-1kb-plus', 'neb-1kb', 'neb-100bp', 'thermo-1kb-plus', 'thermo-1kb', 'thermo-100bp-plus', 'lambda-hindiii', 'thermo-pagerul-prestained', 'thermo-pagerul-plus', 'neb-color-prestained', 'novex-sharp']);
  // not verified: the Bio-Rad bulletin could not be read (its site refuses automated access and serves the manual as a download)
  assert.deepStrictEqual(lib.filter(e => !e.verified).map(e => e.id).sort(), ['biorad-precision-plus']);
  for (const e of lib.filter(x => x.verified)) assert.match(e.source, /compared on \d{4}-\d\d-\d\d/, e.id + ' needs a check date in its source');
  assert.deepStrictEqual(lib.find(e => e.id === 'thermo-1kb').sizes, [10000, 8000, 6000, 5000, 4000, 3500, 3000, 2500, 2000, 1500, 1000, 750, 500, 250], 'GeneRuler 1 kb has 14 fragments, no 20000');
  assert.deepStrictEqual(lib.find(e => e.id === 'invitrogen-1kb-plus').sizes, [15000, 10000, 8000, 7000, 6000, 5000, 4000, 3000, 2000, 1500, 1000, 850, 650, 500, 400, 300, 200, 100], 'the 18 sizes of the maker sheet');
});

test('R-B7.1 the rule itself: verified with no source, or with a blank one, is reported as a problem', () => {
  const ok = { id: 'x', name: 'X', unit: 'bp', sizes: [300, 200, 100], verified: false, source: null };
  assert.deepStrictEqual(Ld.problems(ok), []);
  assert.ok(Ld.problems(Object.assign({}, ok, { verified: true })).some(p => /no source/.test(p)));
  assert.ok(Ld.problems(Object.assign({}, ok, { verified: true, source: '   ' })).some(p => /no source/.test(p)));
  assert.ok(Ld.problems(Object.assign({}, ok, { verified: true, source: 'maker sheet, lot 12' })).length === 0);
  assert.ok(Ld.problems(Object.assign({}, ok, { sizes: [100, 200] })).some(p => /largest first/.test(p)));
  assert.ok(Ld.problems(Object.assign({}, ok, { sizes: [100, 100] })).some(p => /repeated/.test(p)));
  assert.ok(Ld.problems(Object.assign({}, ok, { unit: 'mm' })).some(p => /unit/.test(p)));
  assert.ok(Ld.problems(Object.assign({}, ok, { verified: undefined })).some(p => /verified/.test(p)));
});

test('R-B7.2 a ladder typed by the user is sorted, unverified and sourced as entered; nonsense is refused', () => {
  const r = Ld.fromUser('My ladder 2', '100, 500 250;1000', 'bp');
  assert.deepStrictEqual(r.ladder.sizes, [1000, 500, 250, 100]);
  assert.strictEqual(r.ladder.verified, false); assert.strictEqual(r.ladder.source, 'entered by the user'); assert.strictEqual(r.ladder.id, 'user-my-ladder-2');
  assert.deepStrictEqual(Ld.problems(r.ladder), []);
  assert.strictEqual(Ld.fromUser('k', '70 55 40', 'kDa').ladder.unit, 'kDa');
  assert.match(Ld.fromUser('a', '100').error, /at least two/);
  assert.match(Ld.fromUser('a', '100 100 50').error, /twice/);
  assert.match(Ld.fromUser('a', '100 abc 50').error, /positive number/);
  assert.match(Ld.fromUser('a', '100 -5').error, /positive number/);
});

// Gel on which rf = 0.1 + 0.25 x log10(1000 / size): the bands seen are 1000, 500, 300 and 100 of a ladder 1000, 700, 500, 300, 200, 100.
const LADDER = [1000, 700, 500, 300, 200, 100], rfOf = s => 0.1 + 0.25 * Math.log10(1000 / s);

test('R-B7.3 when the ladder has more sizes than bands seen, the straightest assignment wins', () => {
  const seen = [1000, 500, 300, 100].map(rfOf);
  const r = Ld.assign(seen.slice().reverse(), LADDER.slice().reverse());                  // given in any order
  assert.deepStrictEqual(r.best.sizes, [1000, 500, 300, 100]);
  assert.ok(r.best.rms < 1e-12);
  assert.ok(!r.ambiguous, 'the runner-up is far worse: ' + r.candidates[1].rms);
  assert.strictEqual(r.candidates.length, 3); assert.ok(r.candidates[1].rms > 0.01);
});

test('R-B7.3 equal counts match band for band; the result says how well', () => {
  const r = Ld.assign(LADDER.map(rfOf), LADDER);
  assert.deepStrictEqual(r.best.sizes, LADDER); assert.strictEqual(r.candidates.length, 1); assert.ok(!r.ambiguous);
});

test('R-B7.3 two bands fit any two sizes, so the answer is called ambiguous', () => {
  const r = Ld.assign([0.2, 0.5], LADDER);
  assert.ok(r.ambiguous); assert.match(r.note, /third marker band/);
});

test('R-B7.3 more bands than sizes, and impossible requests, are explained', () => {
  assert.match(Ld.assign([0.1, 0.2, 0.3, 0.4], [300, 200, 100]).error, /only 3 sizes/);
  assert.match(Ld.assign([0.1], [300, 200]).error, /At least two/);
  assert.match(Ld.assign([0.2, 0.2], [300, 200]).error, /same position/);
  assert.match(Ld.assign(Array.from({ length: 12 }, (_, i) => i / 20), Array.from({ length: 40 }, (_, i) => 1000 - i * 10)).error, /Too many ways/);
});

test('R-B7.5 big at the top: input order is normalised, and sizes that cannot fall with distance are refused', () => {
  // the same bands given upside down are put the right way round (largest size to the smallest position)
  const r = Ld.assign([0.7, 0.4, 0.1], [100, 200, 300]);
  assert.deepStrictEqual(r.best.sizes, [300, 200, 100]);
  // equal sizes make a flat line: nothing is bigger at the top
  assert.match(Ld.assign([0.1, 0.4, 0.7], [5, 5, 5]).error, /bigger-at-the-top/);
});

test('R-B7.4 nearest ladder size names a band and says how far off it is', () => {
  const n = Ld.nearest(480, [1000, 500, 300]);
  assert.strictEqual(n.size, 500); assert.ok(Math.abs(n.percent - (-4)) < 1e-9);
  assert.strictEqual(Ld.nearest(400, [500, 300]).size, 500, 'nearer in ratio: 500/400 = 1.25 beats 400/300 = 1.33');
});
