const test = require('node:test');
const assert = require('node:assert');
const abif = require('../app/js/core/abif.js');

// Builds a small ABIF file: a header, the entries' data, then the directory.
function build(entries) {
  const chunks = [], placed = [];
  let offset = 128;
  for (const e of entries) {
    let data;
    if (e.type === 2) data = Buffer.from(e.value, 'latin1');
    else if (e.type === 1) data = Buffer.from(e.value);
    else if (e.type === 4) { data = Buffer.alloc(e.value.length * 2); e.value.forEach((v, i) => data.writeInt16BE(v, i * 2)); }
    else if (e.type === 18) data = Buffer.concat([Buffer.from([e.value.length]), Buffer.from(e.value, 'latin1')]);
    const count = e.type === 18 ? data.length : e.type === 4 ? e.value.length : data.length;
    placed.push({ e, data, count, offset: data.length > 4 ? offset : 0 });
    if (data.length > 4) { chunks.push(data); offset += data.length; }
  }
  const dirOffset = offset;
  const dir = Buffer.alloc(placed.length * 28);
  placed.forEach((p, i) => {
    const o = i * 28;
    dir.write(p.e.name, o, 'latin1'); dir.writeInt32BE(p.e.number, o + 4); dir.writeInt16BE(p.e.type, o + 8);
    dir.writeInt16BE(p.e.type === 4 ? 2 : 1, o + 10); dir.writeInt32BE(p.count, o + 12); dir.writeInt32BE(p.data.length, o + 16);
    if (p.data.length > 4) dir.writeInt32BE(p.offset, o + 20); else p.data.copy(dir, o + 20);
  });
  const head = Buffer.alloc(128);
  head.write('ABIF', 0, 'latin1'); head.writeInt16BE(101, 4);
  head.write('tdir', 6, 'latin1'); head.writeInt32BE(1, 10); head.writeInt16BE(1023, 14); head.writeInt16BE(28, 16);
  head.writeInt32BE(placed.length, 18); head.writeInt32BE(dir.length, 22); head.writeInt32BE(dirOffset, 26);
  return new Uint8Array(Buffer.concat([head, ...chunks, dir]));
}

function sample() {
  const n = 40, wave = k => Array.from({ length: 200 }, (_, i) => Math.round(1000 * Math.exp(-Math.pow((i - 40 - k * 30) / 6, 2))));
  return build([
    { name: 'PBAS', number: 2, type: 2, value: 'GATTACAGATT' },
    { name: 'PCON', number: 2, type: 2, value: String.fromCharCode(60, 55, 50, 40, 30, 20, 10, 5, 3, 2, 2) },   // quality stored as text, as many files do
    { name: 'PLOC', number: 2, type: 4, value: [40, 70, 100, 130, 160, 190, 220, 250, 280, 310, 340] },
    { name: 'FWO_', number: 1, type: 2, value: 'GATC' },
    { name: 'DATA', number: 9, type: 4, value: wave(0) }, { name: 'DATA', number: 10, type: 4, value: wave(1) },
    { name: 'DATA', number: 11, type: 4, value: wave(2) }, { name: 'DATA', number: 12, type: 4, value: wave(3) },
    { name: 'SMPL', number: 1, type: 18, value: 'sample 7' }
  ]);
}

test('bases, quality, peak positions, traces and sample name are read', () => {
  const t = abif.parse(sample());
  assert.strictEqual(t.bases, 'GATTACAGATT');
  assert.deepStrictEqual(t.quality, [60, 55, 50, 40, 30, 20, 10, 5, 3, 2, 2]);
  assert.deepStrictEqual(t.peaks.slice(0, 3), [40, 70, 100]);
  assert.strictEqual(t.order, 'GATC');
  assert.strictEqual(t.length, 200);
  assert.strictEqual(t.name, 'sample 7');
  assert.ok(t.traces.G[40] > 900 && t.traces.A[70] > 900 && t.traces.T[100] > 900 && t.traces.C[130] > 900);
});

test('a file that is not a trace, or is cut short, gives a plain message', () => {
  assert.throws(() => abif.parse(new Uint8Array([1, 2, 3, 4, 5, 6])), /not an ABIF/);
  assert.throws(() => abif.parse(sample().slice(0, 140)), /damaged/);
  assert.throws(() => abif.parse('text'), /not a trace/);
});

test('the good region is the longest stretch of reliable bases', () => {
  const q = [5, 8, 10, 40, 45, 50, 48, 42, 44, 46, 41, 43, 12, 8, 5, 3, 2, 2];
  const r = abif.goodRegion(q, 20, 5);
  assert.deepStrictEqual(r, { from: 3, to: 12 });
  assert.deepStrictEqual(abif.goodRegion([], 20), { from: 0, to: 0 });
  assert.deepStrictEqual(abif.goodRegion([3, 3, 3, 3], 20), { from: 0, to: 0 });
});
