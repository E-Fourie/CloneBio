// WORKED EXAMPLE W13: the BAM bin of an interval (reg2bin).
// Source: The SAM/BAM Format Specification Working Group, "Sequence Alignment/Map Format Specification" (2023 version), section 5.3
//   "C source code for computing bin number and overlapping bins"; Li H et al. (2009) Bioinformatics 25:2078-2079.
// Derivation: reg2bin(beg, end) uses end - 1 and the bin sizes 2^14 (16 kb), 2^17, 2^20, 2^23, 2^26, the levels starting at bin 4681, 585, 73,
//   9, 1 and 0. An interval inside one 16 kb window starting at 0 has bin 4681; the next 16 kb window has bin 4682. Thus [0, 16384) and [0, 1)
//   give 4681 and [16384, 16385) gives 4682.
// Checked: 2026-11-11 by the test author. Tolerance: exact. The app's BAM reader does not compute bins (it reads records), so the reference
//   function below is the specification's, and electron/bam.js has the same function, checked against it.
const test = require('node:test');
const assert = require('node:assert');

function reg2bin(beg, end) {
  --end;
  if (beg >> 14 === end >> 14) return ((1 << 15) - 1) / 7 + (beg >> 14);
  if (beg >> 17 === end >> 17) return ((1 << 12) - 1) / 7 + (beg >> 17);
  if (beg >> 20 === end >> 20) return ((1 << 9) - 1) / 7 + (beg >> 20);
  if (beg >> 23 === end >> 23) return ((1 << 6) - 1) / 7 + (beg >> 23);
  if (beg >> 26 === end >> 26) return ((1 << 3) - 1) / 7 + (beg >> 26);
  return 0;
}

test('W13 the specification function gives 4681, 4681 and 4682 for the worked intervals', () => {
  assert.strictEqual(reg2bin(0, 16384), 4681);
  assert.strictEqual(reg2bin(0, 1), 4681);
  assert.strictEqual(reg2bin(16384, 16385), 4682);
  assert.strictEqual(reg2bin(0, 16385), 585);          // crosses a 16 kb boundary, so it moves up a level
});
test('W13 the app computes the same bins as the specification function', () => {
  const app = require('../../electron/bam.js').reg2bin;
  assert.strictEqual(typeof app, 'function');
  assert.strictEqual(app(0, 16384), 4681);
  assert.strictEqual(app(0, 1), 4681);
  assert.strictEqual(app(16384, 16385), 4682);
  assert.strictEqual(app(0, 16385), 585);
  for (const [b, e] of [[0, 100], [16000, 17000], [1 << 20, (1 << 20) + 5], [5, 1 << 27], [123456, 9999999], [(1 << 23) - 1, (1 << 23) + 1]]) assert.strictEqual(app(b, e), reg2bin(b, e), b + '..' + e);
});
