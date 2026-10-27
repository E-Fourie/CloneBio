const test = require('node:test');
const assert = require('node:assert');
const T = require('../app/js/core/tracks.js');
const A = require('../app/js/core/align.js');

test('a read inside the reference gives its bases at the reference positions, blanks where it does not reach', () => {
  const ref = 'AAACCCGGGTTT', read = 'CCCGGG';
  const r = A.pairwise(ref, read, { mode: 'overlap' });
  const t = T.fromRows(r.a, r.b);
  assert.strictEqual(t.cells, '   CCCGGG   ');
  assert.deepStrictEqual(t.covered, [3, 9]);
  assert.deepStrictEqual([t.matches, t.mismatches, t.deletions, t.insertions], [6, 0, 0, 0]);
});

test('a mismatch, a deletion and an insertion are each found and put at the right reference base', () => {
  const ref = 'ATGGCTAGCTAGGATCCGATCGATTACGGCATCGATCG';
  const read = ref.slice(0, 10) + 'T' + ref.slice(11, 20) + ref.slice(22, 30) + 'GG' + ref.slice(30);       // base 10 changed, 20..21 deleted, GG added before 30
  const r = A.pairwise(ref, read, { mode: 'overlap' });
  const t = T.fromRows(r.a, r.b);
  assert.strictEqual(t.cells.length, ref.length);
  assert.strictEqual(t.cells[10], 'T');
  assert.strictEqual(t.cells.slice(20, 22), '--');
  assert.strictEqual(t.mismatches >= 1 && t.deletions === 2 && t.insertions === 2, true, JSON.stringify(t));
  assert.deepStrictEqual(t.ins.length, 2);
});
