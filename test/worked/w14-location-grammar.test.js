// WORKED EXAMPLE W14: the feature-table location grammar.
// Source: DDBJ/ENA/GenBank Feature Table Definition, version 11 (International Nucleotide Sequence Database Collaboration), section 3.4
//   "Location" (operators complement, join, order; markers < and > for partial ends; a^b for a site between two bases).
// Derivation: join(complement(1..5),10..20) lists two parts in order, the first on the minus strand and the second on the plus strand.
//   complement(join(1..5,10..20)) is the minus-strand copy of the whole join: the parts come out in reverse order, each on the minus strand
//   (10..20 first, then 1..5). <1..>100 is 1..100 with both ends open. 100^101 sits between base 100 and base 101.
// Checked: 2026-11-11 by the test author. Tolerance: exact. The marker and between-bases cases are pending: the reader currently drops the partial
//   markers and stores the site as the range 100..101 with a caret flag (Wave 0 specification 02).
const test = require('node:test');
const assert = require('node:assert');
const fmt = require('../../app/js/core/formats.js');

test('W14 join(complement(1..5),10..20) is two parts, the first on the minus strand', () => {
  const p = fmt.parseLocation('join(complement(1..5),10..20)', 200);
  assert.deepStrictEqual(p.map(x => [x.from, x.to, x.strand]), [[0, 5, -1], [9, 20, 1]]);
});
test('W14 complement(join(1..5,10..20)) is two minus-strand parts in reverse order', () => {
  const p = fmt.parseLocation('complement(join(1..5,10..20))', 200);
  assert.deepStrictEqual(p.map(x => [x.from, x.to, x.strand]), [[9, 20, -1], [0, 5, -1]]);
});
test('W14 <1..>100 keeps both ends partial', { todo: 'spec 02: the reader does not keep partial-end markers' }, () => {
  const p = fmt.parseLocation('<1..>100', 200);
  assert.ok(p[0].partialFrom && p[0].partialTo);
});
test('W14 100^101 is a site between two bases', { todo: 'spec 02: stored as the range 100..101 (with a caret flag) instead of an empty range between the bases' }, () => {
  const p = fmt.parseLocation('100^101', 200);
  assert.strictEqual(p[0].caret, true);
  assert.strictEqual(p[0].from, p[0].to);
});
