// B1: the original is kept and identified, the edit log is append-only, measurement reads stored values only. Spec W1-06 R-B1.2 to R-B1.7.
const test = require('node:test');
const assert = require('node:assert');
const blot = require('../app/js/core/blot.js');

const bytes = Uint8Array.from([1, 2, 3, 4, 5, 6, 7, 8]);

test('R-B1.2 provenance records the file and verifies only identical bytes', () => {
  const p = blot.provenance(bytes, { name: 'a.tif', width: 4, height: 2, bitDepth: 16, channels: 1 });
  assert.strictEqual(p.bytes, 8); assert.strictEqual(p.sha256.length, 64); assert.strictEqual(p.width, 4); assert.strictEqual(p.bitDepth, 16);
  assert.ok(blot.verifyOriginal(p, Uint8Array.from(bytes)));
  const changed = Uint8Array.from(bytes); changed[3] ^= 1;
  assert.ok(!blot.verifyOriginal(p, changed), 'one bit changed');
  assert.ok(!blot.verifyOriginal(p, bytes.subarray(0, 7)), 'shorter');
  assert.ok(!blot.verifyOriginal(null, bytes));
});

test('R-B1.3 the edit log is numbered, append-only and reads no clock', () => {
  const log = blot.createEditLog();
  const a = log.append('crop', { x: 1, y: 2, w: 3, h: 4 }, 'T1'), b = log.append('gamma', { gamma: 0.5 }, 'T2');
  assert.deepStrictEqual([a.n, b.n, log.length], [1, 2, 2]);
  assert.strictEqual(a.at, 'T1');
  assert.strictEqual(log.append('detect-lanes', {}).at, null, 'no time given means none recorded, never a clock reading');
  const es = log.entries(); es.pop(); es.length = 0;
  assert.strictEqual(log.length, 3, 'changing the returned list does not change the log');
  assert.throws(() => { 'use strict'; a.op = 'x'; }, TypeError, 'entries are frozen');
  const params = { k: 1 }; const e = log.append('crop', params); params.k = 2;
  assert.strictEqual(e.params.k, 1, 'parameters are copied');
});

test('R-B1.4 operations are classed; forbidden and unknown ones are refused', () => {
  assert.strictEqual(blot.opClass('gamma'), 'display');
  assert.strictEqual(blot.opClass('crop'), 'geometry');
  assert.strictEqual(blot.opClass('straighten'), 'resample');
  assert.strictEqual(blot.opClass('detect-bands'), 'analysis');
  const log = blot.createEditLog();
  for (const op of blot.OPERATIONS.forbidden) assert.throws(() => log.append(op, {}), /not allowed/, op);
  assert.throws(() => log.append('make-it-prettier', {}), /Unknown operation/);
  assert.strictEqual(log.length, 0, 'nothing was logged by a refused call');
});

test('R-B1.5 quantify refuses display parameters by name and leaves the pixels untouched', () => {
  const raw = Uint16Array.from({ length: 81 }, (_, i) => (i * 37) % 4000), before = Uint16Array.from(raw), rect = { x0: 3, y0: 3, x1: 6, y1: 6 };
  for (const k of ['black', 'white', 'gamma', 'invert', 'levels', 'display']) {
    assert.throws(() => blot.quantify(raw, 9, 9, rect, { [k]: 1 }), new RegExp('"' + k + '"'), k);
  }
  const r = blot.quantify(raw, 9, 9, rect, { background: { method: 'none' } });
  assert.deepStrictEqual(Array.from(raw), Array.from(before), 'bit-identical afterwards');
  let sum = 0; for (let y = 3; y < 6; y++) for (let x = 3; x < 6; x++) sum += raw[y * 9 + x];
  assert.strictEqual(r.rawSum, sum);
  assert.strictEqual(r.netSum, sum);
  assert.throws(() => blot.quantify(raw, 9, 9, { x0: 5, y0: 5, x1: 5, y1: 9 }), /empty/);
});

test('R-B1.6 integrity states resampling, display and a nonlinear display plainly', () => {
  const log = blot.createEditLog();
  log.append('crop', {}); log.append('straighten', { deg: 1.5 }); log.append('gamma', { gamma: 0.6 }); log.append('black', { v: 0.1 });
  const r = blot.integrity(log, { black: 0.1, white: 1, gamma: 0.6, invert: false });
  assert.strictEqual(r.resampled, 1); assert.strictEqual(r.geometric, 1); assert.strictEqual(r.display, 2);
  assert.ok(r.nonlinearDisplay);
  assert.match(r.figureNote, /gamma 0\.6 \(a nonlinear change/);
  assert.match(r.figureNote, /black point 10%/);
  assert.ok(r.notes.some(n => /recomputed by interpolation/.test(n)));
  assert.strictEqual(blot.integrity(blot.createEditLog(), {}).figureNote, 'Display not adjusted.');
});

test('R-B1.7 a result carries the original hash, the log length and the background method', () => {
  const raw = new Uint16Array(81).fill(10), p = blot.provenance(bytes, {}), log = blot.createEditLog(); log.append('crop', {}); log.append('detect-bands', {});
  const r = blot.quantify(raw, 9, 9, { x0: 3, y0: 3, x1: 6, y1: 6 }, { provenance: p, log, background: { method: 'constant', value: 10 } });
  assert.strictEqual(r.originalSha256, p.sha256); assert.strictEqual(r.logLength, 2); assert.strictEqual(r.method, 'constant');
  assert.match(blot.measurementNote(r), /background: constant, original /);
});
