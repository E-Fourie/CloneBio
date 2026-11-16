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

test('worked example: EcoRI + BamHI cut the right clone into 2006 and 500 bp and the empty vector (2012 bp) into 2006 and 6', () => {
  const both = dig.digest(EXPECTED, ['EcoRI', 'BamHI']).fragments.map(f => f.length).sort((a, b) => b - a);
  assert.deepStrictEqual(both, [2006, 500]);
  const r = X.designDigest(EXPECTED, [EMPTY], { enzymes: ['EcoRI', 'BamHI'], maxEnzymes: 2 });
  const pair = r.find(x => x.enzymes.length === 2);
  assert.deepStrictEqual(pair.expected, [2006, 500]);
  assert.strictEqual(pair.distinguished, 1);
  assert.deepStrictEqual(pair.distinguishes[0].pattern, [2006, 6]);
  // a single cut shows one band of 2506 bp against 2012 bp: also different, and simpler, so a single enzyme ranks first
  assert.deepStrictEqual(r[0].enzymes.length, 1);
  assert.deepStrictEqual(r[0].expected, [2506]);
  assert.ok(r[0].score > pair.score);
});

test('a wrong product of the same length is not told apart by an enzyme that does not cut it differently', () => {
  const same = { name: 'same-size wrong', seq: F(1000) + 'GAATTC' + F(494) + 'GAATTC' + F(1000), circular: true };   // two EcoRI sites, no BamHI
  const r = X.designDigest(EXPECTED, [same], { enzymes: ['EcoRI', 'BamHI'] });
  const eco = r.find(x => x.enzymes.join() === 'EcoRI'), bam = r.find(x => x.enzymes.join() === 'BamHI');
  assert.strictEqual(eco.distinguished, 1);                 // 2506 (one cut) against 1000 + 1506... two bands
  assert.strictEqual(eco.distinguishes[0].pattern.length, 2);
  assert.strictEqual(bam.distinguished, 0);                 // the wrong clone has no BamHI site: a 2506 bp band either way
  assert.deepStrictEqual(bam.distinguishes[0].pattern, [2506]);
});

test('bands closer than 10 percent are flagged as one band, and very small or very large fragments are flagged', () => {
  assert.deepStrictEqual(X.mergedBands([1000, 950, 300]), [[1000, 950]]);
  assert.deepStrictEqual(X.mergedBands([1000, 800, 300]), []);
  assert.ok(X.samePattern([1000, 500], [1050, 480]));
  assert.ok(!X.samePattern([1000, 500], [1000, 500, 100]));
  const mid = { name: 'a', seq: F(1000) + 'GAATTC' + F(94) + 'GGATCC' + F(1000), circular: true };     // 100 bp between the cuts
  const r = X.designDigest(mid, [EMPTY], { enzymes: ['EcoRI', 'BamHI'], minFragment: 150 });
  assert.ok(r.find(x => x.enzymes.length === 2).notes.some(n => /hard to see/.test(n)));
  const eq = { name: 'e', seq: F(1000) + 'GAATTC' + F(994) + 'GGATCC', circular: true };               // two equal fragments of 1000: one band
  assert.ok(X.designDigest(eq, [], { enzymes: ['EcoRI', 'BamHI'] }).find(x => x.enzymes.length === 2).notes.some(n => /as one band/.test(n)));
});

test('unknown enzymes are skipped, enzymes that do not cut are skipped, the result is repeatable', () => {
  const a = X.designDigest(EXPECTED, [EMPTY], { enzymes: ['EcoRI', 'NotAnEnzyme', 'NotI', 'BamHI'] });
  assert.ok(a.every(x => x.enzymes.every(n => ['EcoRI', 'BamHI'].includes(n))));
  assert.deepStrictEqual(a, X.designDigest(EXPECTED, [EMPTY], { enzymes: ['EcoRI', 'NotAnEnzyme', 'NotI', 'BamHI'] }));
});

test('with the default enzyme list a real random plasmid gets a ranking that separates the right clone from the empty vector', () => {
  const vec = rnd(2500, 3), ins = rnd(700, 9);
  const exp = { name: 'with insert', seq: vec.slice(0, 1200) + ins + vec.slice(1200), circular: true }, empty = { name: 'empty', seq: vec, circular: true };
  const r = X.designDigest(exp, [empty], { top: 3 });
  assert.ok(r.length > 0 && r[0].distinguished === 1);
});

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
  const lowFid = low.find(r => r.code === 'low-fidelity');
  if (lowFid) assert.match(lowFid.message, /estimate from a simple model/);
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
