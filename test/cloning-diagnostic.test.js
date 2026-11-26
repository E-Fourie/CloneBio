// Wave 1 spec 04, C17: diagnostic digest designer and the "what could go wrong" report.
const test = require('node:test');
const assert = require('node:assert');
const X = require('../app/js/core/diagnostic.js');
const dig = require('../app/js/core/digest.js');
const dna = require('../app/js/core/dna.js');

function rnd(n, seed) { let a = seed, s = ''; for (let i = 0; i < n; i++) { a = (a * 1103515245 + 12345) & 0x7fffffff; s += 'ACGT'[Math.floor((a / 0x7fffffff) * 4)]; } return s; }
const F = k => 'AC'.repeat(k / 2);       // filler with no recognition sites of any enzyme used here
// expected: filler 1000 + EcoRI + filler 494 + BamHI + filler 1000 = 2506 bp circle; the empty vector has the two sites side by side
const EXPECTED = { name: 'right clone', seq: F(1000) + 'GAATTC' + F(494) + 'GGATCC' + F(1000), circular: true };
const EMPTY = { name: 'empty vector', seq: F(1000) + 'GAATTC' + 'GGATCC' + F(1000), circular: true };

test('repeats: a 30 bp direct repeat and an inverted one are found; a sequence without is clean', () => {
  const unit = 'GATCTAGGCTAACGTTCAGGCATTCGGAAC';        // 30 bases
  const seq = rnd(200, 1) + unit + rnd(200, 2) + unit + rnd(100, 3);
  const direct = X.repeats(seq, false, 20, 5);
  assert.ok(direct.length >= 1 && direct[0].length >= 30 && !direct[0].inverted);
  const inv = X.repeats(rnd(200, 1) + unit + rnd(200, 2) + dna.reverseComplement(unit) + rnd(100, 3), false, 20, 20);
  assert.ok(inv.some(r => r.inverted));
  assert.deepStrictEqual(X.repeats(rnd(500, 77), false, 20, 5), []);
});

test('assemblyRisks (golden gate): a site left in the product is a high risk; weak overhang sets and palindromes are reported; nothing is reported for a clean design', () => {
  const clean = rnd(900, 4).replace(/GGTCTC|GAGACC/g, 'GGTGTC');
  const withSite = clean.slice(0, 400) + 'GGTCTC' + clean.slice(400);
  const bad = X.assemblyRisks({ method: 'golden', enzyme: 'BsaI', product: { seq: withSite, circular: true }, parts: [] });
  assert.strictEqual(bad[0].code, 'recut'); assert.strictEqual(bad[0].severity, 'high'); assert.match(bad[0].message, /1 BsaI site/);
  const pal = X.assemblyRisks({ method: 'golden', enzyme: 'BsaI', product: { seq: clean, circular: true }, overhangs: ['GATC', 'AATG'] });
  assert.ok(pal.some(r => r.code === 'overhang-palindrome'));
  const low = X.assemblyRisks({ method: 'golden', enzyme: 'BsaI', product: { seq: clean, circular: true }, overhangs: ['AATG', 'AATC', 'AAGC', 'AAGG', 'ATGC', 'ATCC'] });
  // this set really is weak on the measured counts, so the risk is reported and says the figure is measured, not guessed
  const lowFid = low.find(r => r.code === 'low-fidelity');
  assert.ok(lowFid, 'a set of overhangs that differ by one base is reported as low fidelity');
  assert.match(lowFid.message, /Based on measured ligation counts/);
  assert.match(lowFid.message, /join correctly about \d+% of the time/);
  const none = X.assemblyRisks({ method: 'golden', enzyme: 'BsaI', product: { seq: clean, circular: true }, overhangs: [] });
  assert.ok(!none.some(r => r.severity === 'high'));
});

test('assemblyRisks (overlap, restriction): short or weak overlaps, a single enzyme, a blunt end, many parts, small PCR pieces', () => {
  const r = X.assemblyRisks({ method: 'overlap', overlaps: [{ overlap: 'ACGTACGTAC', tm: 30 }, { overlap: 'ACGTACGTACGTACGTACGT', tm: 58 }, { error: 'No overlap' }], parts: [{ name: 'tiny', seq: 'ACGT'.repeat(10), pcr: true }] });
  assert.ok(r.some(x => x.code === 'short-overlap' && /Joint 1/.test(x.message)));
  assert.ok(r.some(x => x.code === 'weak-overlap'));
  assert.ok(r.some(x => x.code === 'no-overlap' && x.severity === 'high'));
  assert.ok(r.some(x => x.code === 'small-piece'));
  assert.ok(!r.some(x => /Joint 2/.test(x.message)));
  const t = X.assemblyRisks({ method: 'restriction', singleEnzyme: true, endKinds: ['blunt'] });
  assert.ok(t.some(x => x.code === 'single-enzyme') && t.some(x => x.code === 'blunt'));
  const many = X.assemblyRisks({ method: 'golden', enzyme: 'BsaI', parts: Array.from({ length: 8 }, (_, i) => ({ name: 'p' + i })) });
  assert.ok(many.some(x => x.code === 'many-parts'));
});

test('assemblyRisks: repeats and extreme GC in the product, ordered high before medium before low', () => {
  const unit = 'GATCTAGGCTAACGTTCAGGCATTCGGAAC';
  const seq = rnd(300, 1) + unit + rnd(300, 2) + unit + 'GC'.repeat(80) + rnd(100, 8);
  const r = X.assemblyRisks({ method: 'overlap', product: { seq, circular: true } });
  assert.ok(r.some(x => x.code === 'repeats') && r.some(x => x.code === 'gc-rich'));
  const order = { high: 0, medium: 1, low: 2 };
  for (let i = 1; i < r.length; i++) assert.ok(order[r[i - 1].severity] <= order[r[i].severity]);
  assert.ok(r.every(x => x.message.length > 20 && ['high', 'medium', 'low'].includes(x.severity)));
});
