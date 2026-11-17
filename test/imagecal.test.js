// Picture scale, scale bars, z-projection and regions (Wave 2 slice C, B15). Files are built byte by byte from the format descriptions.
const test = require('node:test');
const assert = require('node:assert');
const I = require('../app/js/core/imagecal.js');
const near = (a, b, tol, msg) => assert.ok(Math.abs(a - b) <= tol, (msg || '') + ' ' + a + ' vs ' + b);

const u32 = n => [(n >>> 24) & 255, (n >>> 16) & 255, (n >>> 8) & 255, n & 255];
const chunk = (type, data) => [...u32(data.length), ...[...type].map(c => c.charCodeAt(0)), ...data, 0, 0, 0, 0];     // the CRC is not read
const pngWith = (x, y, unit) => Uint8Array.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, ...chunk('IHDR', [0, 0, 0, 1, 0, 0, 0, 1, 8, 0, 0, 0, 0]), ...chunk('pHYs', [...u32(x), ...u32(y), unit]), ...chunk('IDAT', [0]), ...chunk('IEND', [])]);
function tiffWith(le, xr, unit) {
  const w16 = n => le ? [n & 255, n >> 8] : [n >> 8, n & 255], w32 = n => le ? [n & 255, (n >> 8) & 255, (n >> 16) & 255, (n >>> 24) & 255] : u32(n);
  const entries = [[282, 5, 1, 38], [283, 5, 1, 46]]; if (unit !== null) entries.push([296, 3, 1, unit]);
  const ifdAt = 8, dataAt = ifdAt + 2 + entries.length * 12 + 4;                 // the rationals follow the directory
  const ent = entries.map(([tag, type, count, v]) => [...w16(tag), ...w16(type), ...w32(count), ...(type === 3 ? [...w16(v), 0, 0] : w32(tag === 282 ? dataAt : dataAt + 8))]);
  return Uint8Array.from([le ? 0x49 : 0x4d, le ? 0x49 : 0x4d, ...w16(42), ...w32(ifdAt), ...w16(entries.length), ...[].concat(...ent), 0, 0, 0, 0, ...w32(xr), ...w32(1), ...w32(xr), ...w32(1)]);
}
const jfif = (units, x, y) => Uint8Array.from([0xff, 0xd8, 0xff, 0xe0, 0, 16, 0x4a, 0x46, 0x49, 0x46, 0, 1, 2, units, x >> 8, x & 255, y >> 8, y & 255, 0, 0, 0xff, 0xda, 0, 2]);

test('B15.1 PNG pHYs: 2835 pixels per metre is 352.7 um per pixel', () => {
  const r = I.readCalibration(pngWith(2835, 2835, 1));
  assert.strictEqual(r.source, 'png'); near(r.umPerPixel, 1e6 / 2835, 1e-9); near(r.umPerPixel, 352.73, 0.01);
});
test('B15.1 PNG with no unit gives no size', () => {
  const r = I.readCalibration(pngWith(1, 1, 0)); assert.strictEqual(r.umPerPixel, null); assert.match(r.reason, /no unit/);
});
test('B15.1 TIFF 300 per inch is 84.667 um per pixel, in either byte order; centimetre unit; no unit', () => {
  for (const le of [true, false]) {
    const r = I.readCalibration(tiffWith(le, 300, 2)); assert.strictEqual(r.source, 'tiff'); near(r.umPerPixel, 25400 / 300, 1e-9); near(r.umPerPixel, 84.667, 1e-3);
    near(I.readCalibration(tiffWith(le, 1000, 3)).umPerPixel, 10, 1e-9, 'dots per centimetre');
    assert.strictEqual(I.readCalibration(tiffWith(le, 300, 1)).umPerPixel, null);
  }
  near(I.readCalibration(tiffWith(true, 254, null)).umPerPixel, 100, 1e-9, 'absent unit tag means inch');
});
test('B15.1 JPEG JFIF density in dots per inch and per centimetre; none', () => {
  near(I.readCalibration(jfif(1, 72, 72)).umPerPixel, 25400 / 72, 1e-9); near(I.readCalibration(jfif(2, 100, 100)).umPerPixel, 100, 1e-9);
  assert.strictEqual(I.readCalibration(jfif(0, 1, 1)).umPerPixel, null);
});
test('B15.1 truncated, empty and unknown input give null with a reason, never an exception', () => {
  for (const b of [new Uint8Array(0), pngWith(2835, 2835, 1).slice(0, 20), tiffWith(true, 300, 2).slice(0, 15), jfif(1, 72, 72).slice(0, 12), Uint8Array.from([1, 2, 3, 4, 5, 6, 7, 8, 9])]) {
    const r = I.readCalibration(b); assert.strictEqual(r.umPerPixel, null); assert.ok(r.reason);
  }
});
test('B15.2 fromKnownLength', () => {
  near(I.fromKnownLength(200, 100, 'um').umPerPixel, 0.5, 1e-12); near(I.fromKnownLength(100, 1, 'mm').umPerPixel, 10, 1e-12); near(I.fromKnownLength(10, 5, 'nm').umPerPixel, 0.0005, 1e-12);
  assert.ok(I.fromKnownLength(0, 1, 'um').error); assert.ok(I.fromKnownLength(5, -1, 'um').error); assert.ok(I.fromKnownLength(5, 1, 'furlong').error);
});
test('B15.3 scale bar: 0.5 um per pixel in 100 pixels is 50 um, exactly 100 pixels', () => {
  const b = I.scaleBar(0.5, 100); assert.strictEqual(b.lengthUm, 50); assert.strictEqual(b.widthPx, 100); assert.match(b.label, /^50 .m$/);
  assert.strictEqual(I.scaleBar(0.5, 99).lengthUm, 20);             // 99 pixels is 49.5 um: 20 is the longest of 1, 2, 5 times a power of ten that fits
  assert.strictEqual(I.scaleBar(2, 1000).label, '2 mm'); assert.strictEqual(I.scaleBar(0.001, 100).label, '100 nm');
  assert.ok(I.scaleBar(0, 100).error);
});
test('B15.4 z-projection: max, mean, sum, input untouched, unequal planes refused', () => {
  const a = Uint8Array.from([1, 5, 3]), b = Uint8Array.from([4, 2, 3]), keep = Array.from(a);
  assert.deepStrictEqual(Array.from(I.zProject([a, b], 'max')), [4, 5, 3]); assert.deepStrictEqual(Array.from(I.zProject([a, b], 'mean')), [2.5, 3.5, 3]); assert.deepStrictEqual(Array.from(I.zProject([a, b], 'sum')), [5, 7, 6]);
  assert.deepStrictEqual(Array.from(a), keep);
  assert.throws(() => I.zProject([a, Uint8Array.from([1])], 'max'), e => e.code === 'UNEQUAL_PLANES'); assert.throws(() => I.zProject([a], 'median'), e => e.code === 'BAD_MODE'); assert.throws(() => I.zProject([], 'max'), e => e.code === 'NO_PLANES');
});
test('B15.4 ROI statistics on a 4 x 3 picture', () => {
  // row 0: 1 2 3 4   row 1: 5 6 7 8   row 2: 9 10 11 12
  const raw = Uint8Array.from([1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12]);
  const [r] = I.roiStats(raw, 4, 3, [{ type: 'rect', x0: 1, y0: 1, x1: 3, y1: 3 }]);              // 6 7 / 10 11
  assert.strictEqual(r.area, 4); assert.strictEqual(r.sum, 34); assert.strictEqual(r.mean, 8.5); assert.strictEqual(r.min, 6); assert.strictEqual(r.max, 11); assert.strictEqual(r.clipped, false);
  const [c] = I.roiStats(raw, 4, 3, [{ type: 'rect', x0: 3, y0: 0, x1: 9, y1: 1 }]);              // only the 4 is inside
  assert.strictEqual(c.area, 1); assert.strictEqual(c.sum, 4); assert.strictEqual(c.clipped, true);
  // an ellipse of radius 1.5 x 1.5 centred on (2, 1.5) takes pixels whose centres are within 1.5: centres (1.5,0.5)...(2.5,2.5) region; count by hand: dx,dy in {-.5,.5,1.5} etc.
  const [e] = I.roiStats(raw, 4, 3, [{ type: 'ellipse', cx: 2, cy: 1.5, rx: 1.5, ry: 1.5 }]);
  // pixel centres x = .5,1.5,2.5,3.5 -> dx = -1.5,-.5,.5,1.5 ; y = .5,1.5,2.5 -> dy = -1,0,1 ; inside when dx^2+dy^2 <= 2.25
  // dy=0: all four dx (2.25, .25, .25, 2.25) -> 4 ; dy=+-1: dx=-.5,.5 (1.25) -> 2 each; dx=+-1.5 gives 3.25 -> out.  total 8
  assert.strictEqual(e.area, 8);
  assert.throws(() => I.roiStats(raw, 4, 3, [{ type: 'rect', x0: 10, y0: 10, x1: 12, y1: 12 }]), er => er.code === 'ROI_OUTSIDE');
  assert.throws(() => I.roiStats(raw, 4, 3, [{ type: 'blob' }]), er => er.code === 'BAD_ROI');
  assert.throws(() => I.roiStats(raw, 40, 30, []), er => er.code === 'BAD_SIZE');
});
