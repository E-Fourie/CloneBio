const test = require('node:test');
const assert = require('node:assert');
const { align } = require('../app/js/core/primeralign.js');
const kinds = a => a.ops.map(o => o.t).join('');

test('a perfect primer pairs everywhere', () => {
  const a = align('GATTACAGG', 'GATTACAGG');
  assert.strictEqual(kinds(a), 'mmmmmmmmm');
  assert.strictEqual(a.tail, 0);
});
test('a mismatch is marked where it is', () => {
  const a = align('GATTTCAGG', 'GATTACAGG');
  assert.strictEqual(kinds(a), 'mmmmxmmmm');
  assert.strictEqual(a.ops[4].j, 4);
});
test('a 5′ overhang is a tail, not a run of mismatches', () => {
  const a = align('GGATCCGATTACAGG', 'GATTACAGG');
  assert.strictEqual(a.tail, 6);
  assert.strictEqual(kinds(a), 'tttttt' + 'mmmmmmmmm');
});
test('extra primer letters inside are a bulge between two template bases', () => {
  const a = align('GATTAAACAGGTCC', 'GATTACAGGTCC');
  assert.strictEqual(a.insertions, 2);
  assert.strictEqual(a.tail, 0);
  const ins = a.ops.filter(o => o.t === 'i');
  assert.strictEqual(ins.length, 2);
  assert.ok(ins.every(o => o.after >= 3 && o.after <= 5));
});
test('a template base the primer lacks is a gap in the primer', () => {
  const a = align('GATTCAGGTCC', 'GATTACAGGTCC');
  assert.strictEqual(a.deletions, 1);
  assert.strictEqual(a.tail, 0);
  assert.strictEqual(a.ops.filter(o => o.t === 'd').length, 1);
});
test('a reverse primer is read against the reverse complement of the top strand', () => {
  const dna = require('../app/js/core/dna.js');
  const top = 'TTGGACCTAGGCATC';                       // the stretch the primer sits on
  const primer = dna.reverseComplement(top);
  const a = align(primer, dna.reverseComplement(top));
  assert.strictEqual(a.mismatches + a.insertions + a.deletions + a.tail, 0);
  const b = align(primer.slice(0, 5) + 'A' + primer.slice(6), dna.reverseComplement(top));
  assert.strictEqual(b.mismatches, primer[5] === 'A' ? 0 : 1);
});

test('a primer with two single-base insertions still binds (gapped search)', () => {
  const pcr = require('../app/js/core/pcr.js'), dna = require('../app/js/core/dna.js');
  let seed = 7; const rnd = () => (seed = (seed * 1103515245 + 12345) & 0x7fffffff) / 0x7fffffff;
  let seq = ''; for (let i = 0; i < 600; i++) seq += 'ACGT'[Math.floor(rnd() * 4)];
  const site = seq.slice(200, 240);
  const primer = site.slice(0, 10) + 'A' + site.slice(10, 31) + 'G' + site.slice(31);
  assert.equal(pcr.bindingSites({ seq, circular: false }, primer, { minExact: 12 }).length, 0);
  const hits = pcr.bindingSites({ seq, circular: false }, primer, { minExact: 12, gapped: true });
  assert.equal(hits.length, 1);
  assert.equal(hits[0].strand, 1); assert.equal(hits[0].from, 200); assert.equal(hits[0].to, 240);
  const rc = pcr.bindingSites({ seq, circular: false }, dna.reverseComplement(primer), { minExact: 12, gapped: true });
  assert.equal(rc.length, 1); assert.equal(rc[0].strand, -1); assert.equal(rc[0].from, 200); assert.equal(rc[0].to, 240);
});
