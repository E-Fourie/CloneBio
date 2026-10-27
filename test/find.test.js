const test = require('node:test');
const assert = require('node:assert');
const find = require('../app/js/core/find.js');
const fmt = require('../app/js/core/formats.js');

const d = (seq, circular, molecule) => fmt.makeDoc({ name: 't', seq, circular: !!circular, molecule: molecule || 'DNA' });
const spans = hits => hits.map(h => [h.from, h.to, h.strand]);

test('finds every match, including overlapping ones, on the top strand', () => {
  assert.deepStrictEqual(spans(find.findAll(d('AAAAA'), 'AA', { bothStrands: false })), [[0, 2, 1], [1, 3, 1], [2, 4, 1], [3, 5, 1]]);
});

test('finds the reverse complement on the other strand', () => {
  // GGATCC-free: AAGCTT is palindromic, AAGGTT reads TTCCTT... use a one-sided query
  const hits = find.findAll(d('CCCGGGTTTAAACCC'), 'TTTAAA');   // palindromic: once
  assert.deepStrictEqual(spans(hits), [[6, 12, 1]]);
  // a query that is not its own reverse complement is found on the bottom strand
  assert.deepStrictEqual(spans(find.findAll(d('AAAACCCCTTTT'), 'AAAAGGGG')), [[4, 12, -1]]);
  assert.deepStrictEqual(find.findAll(d('AAAACCCCTTTT'), 'AAAAGGGG', { bothStrands: false }), []);
  assert.deepStrictEqual(spans(find.findAll(d('AAAACCCCTTTT'), 'AAAACCCC')), [[0, 8, 1]]);
});

test('ambiguity codes in the query', () => {
  assert.deepStrictEqual(spans(find.findAll(d('AAGCTTAAGGTT'), 'AAGNTT', { bothStrands: false })), [[0, 6, 1], [6, 12, 1]]);
  assert.deepStrictEqual(spans(find.findAll(d('GGTCTCAGGTCTC'), 'GGTYTC', { bothStrands: false })), [[0, 6, 1], [7, 13, 1]]);
  // an ambiguous base in the sequence only matches a query letter that allows every base it could be
  assert.deepStrictEqual(find.findAll(d('AANAA'), 'AAAAA', { bothStrands: false }), []);
  assert.strictEqual(find.findAll(d('AANAA'), 'AANAA', { bothStrands: false }).length, 1);
});

test('circular sequences are searched across the origin', () => {
  assert.deepStrictEqual(spans(find.findAll(d('TTAAAGGGGGA', true), 'GATT', { bothStrands: false })), [[9, 2, 1]]);
  assert.deepStrictEqual(spans(find.findAll(d('TTAAAGGGGGA', true), 'ATT', { bothStrands: false })), [[10, 2, 1]]);
  assert.deepStrictEqual(find.findAll(d('TTAAAGGGGGA', false), 'ATT', { bothStrands: false }), []);
});

test('protein search: plain letters, X matches anything', () => {
  const p = d('MKTAYIAKQRMKT', false, 'protein');
  assert.deepStrictEqual(spans(find.findAll(p, 'mkt')), [[0, 3, 1], [10, 13, 1]]);
  assert.deepStrictEqual(spans(find.findAll(p, 'AXI')), [[3, 6, 1]]);
});

test('queries are cleaned; an empty query finds nothing', () => {
  assert.strictEqual(find.cleanQuery('DNA', ' ac gt\n12 u'), 'ACGTT');
  assert.deepStrictEqual(find.findAll(d('ACGT'), '   '), []);
  assert.deepStrictEqual(find.findAll(d('AC'), 'ACGTACGT'), []);
});

test('similar sequences are found when a few differences are allowed', () => {
  const find = require('../app/js/core/find.js');
  const doc = { molecule: 'DNA', circular: false, seq: 'AAAA' + 'ACGTACGTAC' + 'TTTT' + 'ACGAACGTAC' + 'GGGG' };
  assert.strictEqual(find.findAll(doc, 'ACGTACGTAC', { bothStrands: false }).length, 1);
  const hits = find.findAll(doc, 'ACGTACGTAC', { bothStrands: false, mismatches: 1 });
  assert.deepStrictEqual(hits.map(h => [h.from, h.mismatches]), [[4, 0], [18, 1]]);
  assert.strictEqual(find.findAll(doc, 'ACGTACGTAC', { bothStrands: false, mismatches: 0 }).length, 1);
});
