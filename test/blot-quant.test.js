// B2 saturation and linear range, B3 background, B4 normalisation. Spec W1-06. Hand-checkable examples next to each test.
const test = require('node:test');
const assert = require('node:assert');
const blot = require('../app/js/core/blot.js');

// A 9 x 9 picture of value `bg`; the 3 x 3 block at x 3..5, y 3..5 holds `band`.
function pic(bg, band, T) {
  const T2 = T || Uint16Array, raw = new T2(81).fill(bg);
  for (let y = 3; y < 6; y++) for (let x = 3; x < 6; x++) raw[y * 9 + x] = band;
  return raw;
}
const RECT = { x0: 3, y0: 3, x1: 6, y1: 6 };

test('R-B3.1 every background method is exact on a flat field: 9 pixels of 100 on a field of 10 is 900 - 90 = 810', () => {
  const raw = pic(10, 100);
  const cases = [{ method: 'none' }, { method: 'constant', value: 10 }, { method: 'ring-median', width: 2 }, { method: 'lane-percentile', percentile: 10 }, { method: 'edge-line', strip: 2 }];
  const expect = [900, 810, 810, 810, 810];
  cases.forEach((bg, i) => {
    const r = blot.quantify(raw, 9, 9, RECT, { background: bg });
    assert.strictEqual(r.netSum, expect[i], bg.method);
    assert.strictEqual(r.rawSum, 900); assert.strictEqual(r.pixels, 9); assert.strictEqual(r.method, bg.method);
  });
});

test('R-B3.1 edge-line follows a background that falls in a straight line (field 10 + 2 per row, band adds 100: net is 900)', () => {
  const raw = new Uint16Array(81);
  for (let y = 0; y < 9; y++) for (let x = 0; x < 9; x++) raw[y * 9 + x] = 10 + 2 * y + (x >= 3 && x < 6 && y >= 3 && y < 6 ? 100 : 0);
  assert.strictEqual(blot.quantify(raw, 9, 9, RECT, { background: { method: 'edge-line', strip: 1 } }).netSum, 900);
  assert.strictEqual(blot.quantify(raw, 9, 9, RECT, { background: { method: 'edge-line', strip: 3 } }).netSum, 900);
  // a single fixed value cannot: mean field in the band rows is 10 + 2 x 4 = 18
  assert.strictEqual(blot.quantify(raw, 9, 9, RECT, { background: { method: 'constant', value: 18 } }).netSum, 900);
});

test('R-B3.1 other bands are left out of the ring and the lane background', () => {
  const raw = pic(10, 100); for (let x = 3; x < 6; x++) for (let y = 6; y < 8; y++) raw[y * 9 + x] = 90;          // a neighbour band just below
  const other = { x0: 3, y0: 6, x1: 6, y1: 8 };
  const withOther = blot.quantify(raw, 9, 9, RECT, { background: { method: 'ring-median', width: 2 }, others: [other] });
  assert.strictEqual(withOther.meanBackground, 10);
  const without = blot.quantify(raw, 9, 9, RECT, { background: { method: 'ring-median', width: 2 } });
  assert.ok(without.meanBackground >= 10, 'the neighbour raises the frame median when it is not excluded');
  const lane = blot.quantify(raw, 9, 9, RECT, { background: { method: 'lane-percentile', percentile: 50 }, others: [other] });
  assert.strictEqual(lane.meanBackground, 10);
  assert.throws(() => blot.quantify(raw, 9, 9, RECT, { background: { method: 'constant' } }), /needs a value/);
  assert.throws(() => blot.quantify(raw, 9, 9, RECT, { background: { method: 'magic' } }), /Unknown background/);
});

test('R-B3.2 negative net pixels are counted, never clamped away', () => {
  const raw = pic(10, 100), r = blot.quantify(raw, 9, 9, RECT, { background: { method: 'constant', value: 150 } });
  assert.strictEqual(r.negativePixels, 9);
  assert.strictEqual(r.netSum, 900 - 9 * 150, 'the sum keeps its sign: -450');
  assert.ok(r.flags.includes('negative-pixels'));
});

test('R-B3.2 dark bands on a light field: 8-bit field 200, band 100 gives signal 155 over background 55, net 9 x 100 = 900', () => {
  const raw = pic(200, 100, Uint8Array);
  const r = blot.quantify(raw, 9, 9, RECT, { polarity: 'dark', background: { method: 'ring-median', width: 2 } });
  assert.strictEqual(r.rangeTop, 255); assert.strictEqual(r.meanBackground, 55); assert.strictEqual(r.netSum, 900);
});

test('R-B3.3 the sensitivity table shows how far the answer moves with the method', () => {
  const flat = blot.sensitivity(pic(10, 100), 9, 9, RECT, {}, [{ method: 'constant', value: 10 }, { method: 'ring-median', width: 2 }, { method: 'edge-line' }]);
  assert.strictEqual(flat.spread, 0); assert.ok(!flat.unstable);
  flat.rows.forEach(r => { assert.strictEqual(r.net, 810); assert.strictEqual(r.ratio, 1); });
  // a field that brightens to the right: ring median and a fixed value disagree
  const raw = new Uint16Array(81); for (let y = 0; y < 9; y++) for (let x = 0; x < 9; x++) raw[y * 9 + x] = 10 + 10 * x + (x >= 3 && x < 6 && y >= 3 && y < 6 ? 100 : 0);
  const s = blot.sensitivity(raw, 9, 9, RECT, {}, [{ method: 'none' }, { method: 'constant', value: 10 }, { method: 'ring-median', width: 3 }]);
  assert.ok(s.unstable, 'spread ' + s.spread);
  assert.ok(s.rows.every(r => isFinite(r.net)));
  const bad = blot.sensitivity(pic(10, 100), 9, 9, RECT, {}, [{ method: 'none' }, { method: 'constant' }]);
  assert.ok(bad.rows[1].error, 'a method that cannot run is reported on its row, not thrown');
});

test('R-B2.1 saturation: the data range comes from the bit depth, or from the data (255 or 65535)', () => {
  const raw16 = pic(100, 65535);
  let s = blot.saturation(raw16, RECT, { width: 9, height: 9 });
  assert.strictEqual(s.level, 65535); assert.strictEqual(s.saturatedPixels, 9); assert.strictEqual(s.fraction, 1); assert.ok(s.saturated);
  const raw12 = pic(100, 4095);                                              // a 12-bit camera in a 16-bit file: only the stated depth knows
  assert.ok(!blot.saturation(raw12, RECT, { width: 9, height: 9 }).saturated, 'without the depth 4095 is far from 65535');
  s = blot.saturation(raw12, RECT, { width: 9, height: 9, bitDepth: 12 });
  assert.ok(s.saturated); assert.strictEqual(s.level, 4095);
  assert.strictEqual(blot.saturation(pic(100, 255, Uint8Array), RECT, { width: 9, height: 9 }).level, 255);
});

test('R-B2.1 a few saturated pixels below the fraction do not flag; at the fraction they do', () => {
  const raw = new Uint16Array(10000).fill(1000); raw[0] = 65535;                  // 1 of 10,000 pixels = 0.01%
  const rect = { x0: 0, y0: 0, x1: 100, y1: 100 };
  assert.ok(!blot.saturation(raw, rect, { width: 100, height: 100 }).saturated);
  for (let i = 1; i < 50; i++) raw[i] = 65535;                                     // 50 of 10,000 = 0.5%
  assert.ok(blot.saturation(raw, rect, { width: 100, height: 100 }).saturated);
});

test('R-B2.2 a band on saturated pixels is flagged saturated; one close to the top is flagged near-saturation', () => {
  assert.ok(blot.quantify(pic(100, 65535), 9, 9, RECT).flags.includes('saturated'));
  const near = blot.quantify(pic(100, 64000), 9, 9, RECT);
  assert.ok(near.flags.includes('near-saturation') && !near.flags.includes('saturated'));
  assert.deepStrictEqual(blot.quantify(pic(100, 20000), 9, 9, RECT).flags, []);
});

test('R-B2.3 for dark bands the bottom of the range is the saturated end', () => {
  const raw = pic(200, 0, Uint8Array), s = blot.saturation(raw, RECT, { width: 9, height: 9, polarity: 'dark' });
  assert.strictEqual(s.end, 'bottom'); assert.ok(s.saturated); assert.strictEqual(s.level, 0);
  assert.ok(!blot.saturation(pic(200, 100, Uint8Array), RECT, { width: 9, height: 9, polarity: 'dark' }).saturated);
});

test('R-B2.4 the linear range: signal 10 per unit of load up to 8, then the signal flattens', () => {
  const pts = [[1, 10], [2, 20], [4, 40], [8, 80], [16, 100], [32, 105]].map(([load, signal]) => ({ load, signal }));
  const { range } = blot.linearRange(pts);
  assert.strictEqual(range.lo, 1); assert.strictEqual(range.hi, 8); assert.strictEqual(range.points, 4);
  assert.ok(Math.abs(range.slope - 10) < 1e-9); assert.ok(Math.abs(range.intercept) < 1e-9); assert.ok(Math.abs(range.r2 - 1) < 1e-12);
  assert.deepStrictEqual(range.outside, [16, 32]);
  assert.strictEqual(range.signalLo, 10); assert.strictEqual(range.signalHi, 80);
});

test('R-B2.4 the linear range can start above the lowest load (a floor under the faintest points)', () => {
  const pts = [[1, 1], [2, 8], [4, 28], [8, 68], [16, 148]].map(([load, signal]) => ({ load, signal }));   // signal = 10 x load - 12 from load 2 up; load 1 is 1, not -2
  const { range } = blot.linearRange(pts, { tolerance: 0.05 });
  assert.ok(range && range.lo >= 2, JSON.stringify(range));
});

test('R-B2.4 too few points, or none straight enough, returns null with a reason', () => {
  assert.strictEqual(blot.linearRange([{ load: 1, signal: 1 }, { load: 2, signal: 2 }]).range, null);
  assert.match(blot.linearRange([{ load: 1, signal: 1 }, { load: 2, signal: 2 }]).reason, /Three or more/);
  const curved = [[1, 1], [2, 8], [3, 27], [4, 64]].map(([load, signal]) => ({ load, signal }));
  const r = blot.linearRange(curved, { tolerance: 0.05 });
  assert.strictEqual(r.range, null); assert.match(r.reason, /5%/);
});

test('R-B2.5 flagBands marks results below, inside and above the signal range', () => {
  const { range } = blot.linearRange([[1, 10], [2, 20], [4, 40], [8, 80], [16, 100]].map(([load, signal]) => ({ load, signal })));
  const out = blot.flagBands([{ netSum: 5 }, { netSum: 50 }, { netSum: 120 }], range);
  assert.deepStrictEqual(out.map(r => r.rangeFlag), ['belowRange', 'inRange', 'aboveRange']);
  assert.strictEqual(blot.flagBands([{ netSum: 5 }], null)[0].rangeFlag, 'unknown');
});

test('R-B4.1 normalise to a control: targets 20, 40, 10 over controls 10, 10, 5 are 2, 4, 2; against lane 1 they are 1, 2, 1', () => {
  const r = blot.normalise([{ id: 'a', target: 20, control: 10 }, { id: 'b', target: 40, control: 10 }, { id: 'c', target: 10, control: 5 }]);
  assert.deepStrictEqual(r.rows.map(x => x.normalised), [2, 4, 2]);
  assert.deepStrictEqual(r.rows.map(x => x.relative), [1, 2, 1]);
  assert.strictEqual(r.reference, 'a');
  const byC = blot.normalise([{ id: 'a', target: 20, control: 10 }, { id: 'c', target: 10, control: 5 }, { id: 'b', target: 40, control: 10 }], { reference: 'b' });
  assert.deepStrictEqual(byC.rows.map(x => x.relative), [0.5, 0.5, 1]);
  assert.strictEqual(byC.rows.find(x => x.id === 'b').relative, 1, 'the reference lane is exactly 1');
});

test('R-B4.2 a zero, negative or missing control gives no number and a reason, never 1', () => {
  const r = blot.normalise([{ id: 'a', target: 20, control: 0 }, { id: 'b', target: 40, control: 10 }, { id: 'c', target: 5 }]);
  assert.strictEqual(r.rows[0].normalised, null); assert.match(r.rows[0].reason, /nothing to divide/);
  assert.strictEqual(r.rows[2].normalised, null);
  assert.strictEqual(r.reference, 'b', 'the first lane with a number is the reference');
  assert.strictEqual(r.rows[1].relative, 1);
});

test('R-B4.3 a control that varies a lot, or is flagged, gives warnings', () => {
  const even = blot.normalise([{ id: 1, target: 1, control: 100 }, { id: 2, target: 1, control: 105 }, { id: 3, target: 1, control: 95 }]);
  assert.deepStrictEqual(even.warnings, []);
  const uneven = blot.normalise([{ id: 1, target: 1, control: 10 }, { id: 2, target: 1, control: 10 }, { id: 3, target: 1, control: 30, controlFlags: ['saturated'] }]);
  assert.ok(uneven.controlCv > 0.3);
  assert.ok(uneven.warnings.some(w => /varies by/.test(w)));
  assert.ok(uneven.rows[2].warnings.some(w => /saturated/.test(w)));
});

test('R-B4.4 a calibrator lane makes blots comparable: blot B reads the calibrator at 4 where A read 2, so B is halved', () => {
  const out = blot.calibrate([
    { id: 'A', calibratorId: 1, values: [{ id: 1, value: 2 }, { id: 2, value: 4 }] },
    { id: 'B', calibratorId: 1, values: [{ id: 1, value: 4 }, { id: 2, value: 6 }, { id: 3, value: null }] },
    { id: 'C', calibratorId: 9, values: [{ id: 1, value: 3 }] },
    { id: 'D', calibratorId: 1, values: [{ id: 1, value: 0 }] }
  ]);
  assert.strictEqual(out.baseline, 2);
  assert.deepStrictEqual(out.blots.map(b => b.factor), [1, 0.5]);
  assert.deepStrictEqual(out.blots[1].values.map(v => v.value), [2, 3, null]);
  assert.deepStrictEqual(out.blots[1].values[0].value, out.blots[0].values[0].value, 'the calibrator lane agrees on both');
  assert.deepStrictEqual(out.left.map(l => l.id), ['C', 'D']);
});
