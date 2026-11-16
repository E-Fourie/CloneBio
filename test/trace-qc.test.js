// Q2 trimming window and dye blobs, Q3 mixed peaks and ambiguity codes (Wave 1 spec 05). Synthetic traces from test/helpers/synthtrace.js.
const test = require('node:test');
const assert = require('node:assert');
const Q = require('../app/js/core/trace-qc.js');
const { make } = require('./helpers/synthtrace.js');

const SEQ = 'ACGTACGTACGTTGCATGCAAGCTTGGATCCAGTCAGTCATGCA';   // 44 bases

test('Q3 a second peak at half height is called with the IUPAC code of the two bases', () => {
  const t = make(SEQ, { second: { 4: ['G', 0.5] } });                 // base 5 is A, with a G peak half as tall
  const m = Q.mixedPeaks(t);
  assert.strictEqual(m.calls.length, 1);
  const c = m.calls[0];
  assert.strictEqual(c.index, 4);
  assert.deepStrictEqual(c.set, ['A', 'G']);
  assert.strictEqual(c.code, 'R');                                     // A or G is R
  assert.ok(Math.abs(c.ratio - 0.5) < 0.01);
  assert.strictEqual(Q.withAmbiguity(t, m).slice(0, 8), 'ACGTRCGT');
});

test('Q3 a small second peak (10 percent) is noise, 30 percent of a C and T is Y, and every IUPAC pair maps to its code', () => {
  const t = make(SEQ, { second: { 7: ['C', 0.1], 12: ['C', 0.3] } });   // base 13 is a T
  const m = Q.mixedPeaks(t);
  assert.deepStrictEqual(m.calls.map(c => c.index), [12]);              // only the 30 percent one
  assert.strictEqual(m.calls[0].code, 'Y');                              // C or T
  const pairs = { AG: 'R', CT: 'Y', CG: 'S', AT: 'W', GT: 'K', AC: 'M', CGT: 'B', AGT: 'D', ACT: 'H', ACG: 'V', ACGT: 'N' };
  for (const [set, code] of Object.entries(pairs)) assert.strictEqual(Q.codeFor(set.split('').reverse()), code);
});

test('Q3 the shoulder of a neighbouring peak is not a second peak, and a low trace is not read at all', () => {
  const t = make('AAAAAAAAAAAA', { spacing: 6, sigma: 2 });             // tight spacing: tails of neighbours reach other positions, but only in A
  assert.strictEqual(Q.mixedPeaks(t).calls.length, 0);
  const weak = make(SEQ, { height: 30, second: { 4: ['G', 0.9] } });
  assert.strictEqual(Q.mixedPeaks(weak).calls.length, 0, 'below the minimum height');
});

test('Q3 a stretch of mixed positions is reported as a region', () => {
  const second = {};
  for (let k = 20; k < 28; k++) second[k] = [SEQ[k] === 'T' ? 'C' : 'T', 0.6];
  const m = Q.mixedPeaks(make(SEQ, { second }));
  assert.ok(m.calls.length >= 8);
  assert.ok(m.regions.length === 1 && m.regions[0].from <= 20 && m.regions[0].to >= 27, JSON.stringify(m.regions));
});

test('Q2 the automatic window follows quality; a manual window is clamped to the read and flagged', () => {
  const q = new Array(44).fill(40);
  for (let i = 0; i < 6; i++) { q[i] = 5; q[43 - i] = 5; }
  const t = make(SEQ, { quality: q });
  const a = Q.trim(t);
  assert.strictEqual(a.manual, false);
  assert.ok(a.from >= 4 && a.from <= 7 && a.to >= 37 && a.to <= 40, JSON.stringify(a));
  const m = Q.trim(t, { from: 10, to: 9999 });
  assert.strictEqual(m.manual, true);
  assert.deepStrictEqual([m.from, m.to], [10, 44]);
  assert.deepStrictEqual(m.auto, a.auto, 'the automatic suggestion is kept beside the manual window');
  assert.strictEqual(Q.trim(t, { from: 30, to: 10 }).to, 30, 'an inverted window becomes empty, not negative');
});

test('Q2 a run of wide weak peaks is a dye blob, is masked as N with quality 0, and ordinary peaks are not', () => {
  const q = new Array(44).fill(40);
  for (let k = 14; k < 17; k++) q[k] = 8;
  const t = make(SEQ, { quality: q, blobs: [[14, 17]] });
  const blobs = Q.findBlobs(t);
  assert.deepStrictEqual(blobs, [{ from: 13, to: 18 }], 'three blob bases plus one on each side');
  const tr = Q.trim(t, { from: 0, to: 44 });
  const cut = Q.applyTrim(t, tr);
  assert.strictEqual(cut.masked, 5);
  assert.strictEqual(cut.bases.slice(13, 18), 'NNNNN');
  assert.deepStrictEqual(cut.quality.slice(13, 18), [0, 0, 0, 0, 0]);
  assert.strictEqual(cut.bases.slice(0, 13), SEQ.slice(0, 13));
  assert.deepStrictEqual(Q.findBlobs(make(SEQ)), []);
  assert.strictEqual(Q.applyTrim(t, Q.trim(t, { from: 0, to: 44, maskBlobs: false })).masked, 0, 'masking can be switched off');
});

test('Q2 a wide peak with good quality is kept (it is a real peak, not a blob)', () => {
  const t = make(SEQ, { blobs: [[14, 17]] });   // wide but quality stays 40
  assert.deepStrictEqual(Q.findBlobs(t), []);
});
