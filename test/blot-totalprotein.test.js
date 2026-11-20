// Total protein from a second picture matched lane for lane, and the linear range picked from a dilution series (spec W1-06 section 6, built 2026-11-21).
const test = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const path = require('node:path');
const blot = require('../app/js/core/blot.js');
const cellstats = require('../app/js/core/cellstats.js');

// A 30 x 10 stain picture of three 10-wide lanes on a background of 10. Lane 1 holds 100 on each of 20 pixels (rows 2 to 6 of an inner 4-wide strip),
// so its net signal is (100 - 10) * 20 = 1800 by hand; lane 2 holds half as much; lane 3 is empty.
function stain() {
  const w = 30, h = 10, raw = new Uint16Array(w * h).fill(10);
  for (let y = 2; y < 7; y++) for (let x = 3; x < 7; x++) raw[y * w + x] = 100;      // lane 1: 20 pixels
  for (let y = 2; y < 7; y++) for (let x = 13; x < 15; x++) raw[y * w + x] = 100;    // lane 2: 10 pixels
  for (let y = 2; y < 7; y++) for (let x = 15; x < 17; x++) raw[y * w + x] = 55;     // lane 2: 10 pixels at 55
  return { w, h, raw };
}
const lanes = [{ id: 1, x0: 0, x1: 10, y0: 0, y1: 10 }, { id: 2, x0: 10, x1: 20, y0: 0, y1: 10 }, { id: 3, x0: 20, x1: 30, y0: 0, y1: 10 }];

test('total protein: whole-lane net signal with a fixed background is exact on a worked example', () => {
  const s = stain(), r = blot.totalProtein(s.raw, s.w, s.h, lanes, { polarity: 'bright', background: { method: 'constant', value: 10 } });
  assert.strictEqual(r.rows[0].signal, 1800);                               // 20 pixels x (100 - 10)
  assert.strictEqual(r.rows[1].signal, 10 * 90 + 10 * 45);                  // 900 + 450
  assert.strictEqual(r.rows[2].signal, 0);
  assert.strictEqual(r.method, 'constant');
});

test('total protein: a low percentile of each lane is its background', () => {
  const s = stain(), r = blot.totalProtein(s.raw, s.w, s.h, lanes, { polarity: 'bright', background: { method: 'lane-percentile', percentile: 10 } });
  assert.strictEqual(r.rows[0].signal, 1800);                               // the 10th percentile of lane 1 is 10, the empty field
  assert.strictEqual(r.rows[2].signal, 0);
});

test('total protein never alters the stain picture and refuses display settings, and carries the SHA-256 of the file', () => {
  const s = stain(), before = Uint16Array.from(s.raw), prov = blot.provenance(new Uint8Array([1, 2, 3]), { name: 'stain.tif', width: s.w, height: s.h });
  const r = blot.totalProtein(s.raw, s.w, s.h, lanes, { polarity: 'bright', background: { method: 'lane-percentile' }, provenance: prov });
  assert.deepStrictEqual(Array.from(s.raw), Array.from(before), 'the stored values are bit-identical afterwards');
  assert.strictEqual(r.originalSha256, prov.sha256);
  for (const k of ['black', 'white', 'gamma', 'invert']) assert.throws(() => blot.totalProtein(s.raw, s.w, s.h, lanes, { [k]: 1 }), new RegExp('"' + k + '"'));
});

test('total protein: a lane on saturated pixels is flagged, and a lane outside the picture is an error row, not a zero', () => {
  const w = 10, h = 10, raw = new Uint16Array(w * h).fill(65535);
  const r = blot.totalProtein(raw, w, h, [{ id: 'a', x0: 0, x1: 5, y0: 0, y1: 10 }, { id: 'b', x0: 8, x1: 12, y0: 0, y1: 10 }], { polarity: 'bright', bitDepth: 16 });
  assert.strictEqual(r.rows[0].saturation.saturated, true);
  assert.ok(r.rows[1].error && Number.isNaN(r.rows[1].signal));
  assert.ok(r.warnings.length === 1);
});

test('mapLanes: same size is the identity, a bigger picture scales the lanes, a shift moves them, outside is dropped, a different shape is warned', () => {
  const same = blot.mapLanes(lanes, { w: 30, h: 10 }, { w: 30, h: 10 });
  assert.deepStrictEqual(same.lanes.map(l => [l.x0, l.x1, l.y0, l.y1]), lanes.map(l => [l.x0, l.x1, l.y0, l.y1]));
  assert.deepStrictEqual(same.warnings, []);
  const big = blot.mapLanes(lanes, { w: 30, h: 10 }, { w: 60, h: 20 });
  assert.deepStrictEqual([big.lanes[1].x0, big.lanes[1].x1, big.lanes[1].y1], [20, 40, 20]);
  assert.match(big.warnings[0], /scaled by 2/);
  const sh = blot.mapLanes(lanes, { w: 30, h: 10 }, { w: 30, h: 10 }, { dx: 5, dy: 1 });
  assert.deepStrictEqual([sh.lanes[0].x0, sh.lanes[0].y0], [5, 1]);
  assert.strictEqual(sh.dropped.length, 0);
  assert.ok(sh.warnings.some(w => /cut at the edge/.test(w)));
  const gone = blot.mapLanes(lanes, { w: 30, h: 10 }, { w: 30, h: 10 }, { dx: 25 });
  assert.strictEqual(gone.dropped.length, 2);
  const odd = blot.mapLanes(lanes, { w: 30, h: 10 }, { w: 30, h: 30 });
  assert.match(odd.warnings[0], /different shape/);
});

test('total protein lane signals normalise a target lane for lane, and a zero lane gives no number', () => {
  const s = stain(), tp = blot.totalProtein(s.raw, s.w, s.h, lanes, { polarity: 'bright', background: { method: 'constant', value: 10 } });
  const n = blot.normalise([{ id: 1, target: 900, control: tp.rows[0].signal }, { id: 2, target: 900, control: tp.rows[1].signal }, { id: 3, target: 900, control: tp.rows[2].signal }], { reference: 1 });
  assert.strictEqual(n.rows[0].relative, 1);
  assert.strictEqual(n.rows[1].normalised, 900 / 1350);
  assert.ok(Math.abs(n.rows[1].relative - 1800 / 1350) < 1e-12);
  assert.strictEqual(n.rows[2].normalised, null);
  assert.match(n.rows[2].reason, /zero/);
});

test('seriesLoads: a two-fold series, a halving series, and refusals', () => {
  assert.deepStrictEqual(blot.seriesLoads(1, 2, 5).loads, [1, 2, 4, 8, 16]);
  assert.deepStrictEqual(blot.seriesLoads(16, 0.5, 5).loads, [16, 8, 4, 2, 1]);
  for (const a of [[0, 2, 5], [1, 1, 5], [1, 2, 0], [1, 2, 2.5], [1, -2, 3]]) assert.ok(blot.seriesLoads(...a).error, a.join());
});

test('autoLinearRange: the straight part of a series that flattens at the top is found, and saturated lanes are set aside first', () => {
  const loads = [1, 2, 4, 8, 16, 32], sig = [10, 20, 40, 80, 120, 130];             // straight to load 8, then it bends
  const r = blot.autoLinearRange(loads.map((l, i) => ({ load: l, signal: sig[i] })));
  assert.ok(r.range); assert.strictEqual(r.range.lo, 1); assert.strictEqual(r.range.hi, 8); assert.deepStrictEqual(r.range.outside, [16, 32]);
  assert.match(r.note, /convention/);
  // flag every lane by its signal against that range
  const flags = blot.flagBands(sig.map((v, i) => ({ netSum: v, bandId: i })), r.range).map(x => x.rangeFlag);
  assert.deepStrictEqual(flags, ['inRange', 'inRange', 'inRange', 'inRange', 'aboveRange', 'aboveRange']);
  // the same series with the 16 lane saturated: it is left out of the search and named
  const sat = blot.autoLinearRange(loads.map((l, i) => ({ load: l, signal: sig[i], saturated: l === 16 })));
  assert.deepStrictEqual(sat.setAside, [{ load: 16, reason: 'saturated' }]);
  assert.strictEqual(sat.range.hi, 8);
  // too few points
  assert.strictEqual(blot.autoLinearRange([{ load: 1, signal: 1 }, { load: 2, signal: 2 }]).range, null);
});

test('autoLinearRange: noisy points, a point with no signal and a zero load are set aside with a reason, never guessed', () => {
  const r = blot.autoLinearRange([{ load: 0, signal: 5 }, { load: 1, signal: 10 }, { load: 2, signal: NaN }, { load: 4, signal: 40 }, { load: 8, signal: 80 }, { load: 16, signal: 160 }]);
  assert.deepStrictEqual(r.setAside.map(x => x.reason).sort(), ['no signal', 'no usable load']);
  assert.strictEqual(r.range.points, 4);
});

test('the defaults that are conventions say so in plain words', () => {
  assert.ok(blot.CONVENTIONS.length >= 4 && blot.CONVENTIONS.every(c => /convention of this program, not a published standard/.test(c.text)));
  assert.ok(cellstats.CONVENTIONS.every(c => /convention of this program, not a published standard/.test(c.text)));
  const r = cellstats.concentration({ count: 5, squares: 1, dilution: 1, chamber: 'neubauer' });
  assert.ok(r.error || r.notes.some(n => /convention of this program/.test(n)));
});

test('the gel image tab wires the total-protein picture and the series controls, and keeps display settings out of them', () => {
  const src = fs.readFileSync(path.join(__dirname, '..', 'app', 'js', 'views', 'gel-image-tab.js'), 'utf8'), tpl = src.slice(src.indexOf('const TEMPLATE'), src.indexOf('`;', src.indexOf('const TEMPLATE')));
  for (const id of ['tp-box', 'b-tp', 'b-tpx', 'f-tp', 'tp-note', 'sel-tppol', 'n-tpdx', 'n-tpdy', 'sel-lmode', 'load-series', 'n-lfirst', 'n-lstep', 'sel-lsig']) assert.ok(tpl.includes('id="gi-' + id + '"'), id);
  for (const m of src.match(/Q\.(totalProtein|mapLanes)\([^;]*;/g) || []) assert.ok(!/black|white|gamma|invert/.test(m), m);
  for (const op of ['total-protein-picture', 'total-protein-clear', 'load-series', 'linear-range-auto']) assert.strictEqual(blot.opClass(op), 'analysis', op);
});
