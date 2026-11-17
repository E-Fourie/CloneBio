// Wave 2 slice A, A4: explain-this-digest and explain-this-construct by fixed rules. The enforced rule: every number in an explanation is read from the
// computed result at a stated path, and the finished text, scanned for numerals, holds nothing else.
const test = require('node:test');
const assert = require('node:assert');
const E = require('../app/js/core/explain.js');
const digest = require('../app/js/core/digest.js');
const C = require('../app/js/core/cloning.js');
const enz = require('../app/js/core/enzymes.js');
const fmt = require('../app/js/core/formats.js');

// The numerals in a finished text, after the names copied from the input are taken out (enzyme and sequence names can hold digits) and the
// prime marks in 5' and 3' are taken out.
function numeralsIn(sentence) {
  let t = sentence.text;
  for (const n of sentence.names) t = t.split(n).join('');
  t = t.replace(/[35]['′]/g, '');
  return (t.match(/\d+/g) || []).map(Number);
}
function checkAll(ctx, ex) {
  assert.ok(ex.sentences.length >= 2);
  for (const s of ex.sentences) {
    for (const { value, path } of s.numbers) assert.strictEqual(E.resolve(ctx, path), value, 'path ' + path + ' in: ' + s.text);
    assert.deepStrictEqual(numeralsIn(s), s.numbers.map(x => x.value), 'numerals in "' + s.text + '" are exactly the ones read from the result');
  }
  assert.strictEqual(ex.text, ex.sentences.map(s => s.text).join(' '));
}

// A 100 bp ring: 20 filler bases, GAATTC (EcoRI, cuts after G), 30 filler, GGATCC (BamHI, cuts after G), then 38 filler bases = 100 bases.
// EcoRI cuts the top strand between 20+1 and 21+... : G^AATTC so cut at 21; BamHI G^GATCC at 20 + 6 + 30 + 1 = 57. Fragments: 57 - 21 = 36 and 100 - 36 = 64.
const filler = (n, seed) => { let s = '', x = seed; while (s.length < n) { x = (x * 1103515245 + 12345) & 0x7fffffff; s += 'ACGT'[(x >> 16) & 3]; } return s; };
const F1 = 'ACACACACACACACACACAC', F2 = 'CTCTCTCTCTCTCTCTCTCTCTCTCTCTCT', F3 = 'TCTCTCTCTCTCTCTCTCTCTCTCTCTCTCTCTCTCTC';
const RING = F1 + 'GAATTC' + F2 + 'GGATCC' + F3;
const doc = fmt.makeDoc({ name: 'ring100', seq: RING, circular: true, features: [] });

test('the worked ring: 100 bp, EcoRI and BamHI each cut once, fragments 64 and 36', () => {
  assert.strictEqual(RING.length, 100);
  const r = digest.digest(doc, ['EcoRI', 'BamHI']);
  assert.deepStrictEqual(r.fragments.map(f => f.length).sort((a, b) => b - a), [64, 36]);
});

test('explainDigest: sentences for the sequence, each enzyme, the fragments (largest first) and the overhangs; every number comes from the result', () => {
  const result = digest.digest(doc, ['EcoRI', 'BamHI']), ctx = { doc, result };
  const ex = E.explainDigest(ctx);
  checkAll(ctx, ex);
  assert.match(ex.text, /"ring100" is 100 bp long and circular/);
  assert.match(ex.text, /EcoRI cuts at 1 site\./);
  assert.match(ex.text, /BamHI cuts at 1 site\./);
  assert.match(ex.text, /2 fragments result: 64 bp and 36 bp\./);
  assert.match(ex.text, /EcoRI leaves a 5' overhang of 4 bases, AATT/);
  assert.match(ex.text, /BamHI leaves a 5' overhang of 4 bases, GATC/);
});

test('explainDigest: one cut in a ring, no cut, a linear sequence, an unknown name and a blunt cutter', () => {
  const one = { doc, result: digest.digest(doc, ['EcoRI']) };
  checkAll(one, E.explainDigest(one));
  assert.match(E.explainDigest(one).text, /One cut opens the ring into a single straight piece as long as the whole ring, 100 bp/);
  const none = { doc, result: digest.digest(doc, ['NotI']) };
  checkAll(none, E.explainDigest(none));
  assert.match(E.explainDigest(none).text, /NotI has no site in this sequence/); assert.match(E.explainDigest(none).text, /Nothing cuts, so the sequence stays whole at 100 bp/);
  const lin = fmt.makeDoc({ name: 'lin', seq: RING, circular: false, features: [] });
  const l = { doc: lin, result: digest.digest(lin, ['EcoRI', 'BamHI', 'NoSuchEnzyme']) };
  checkAll(l, E.explainDigest(l));
  assert.match(E.explainDigest(l).text, /3 fragments result/); assert.match(E.explainDigest(l).text, /not in the list/);
  const blunt = { doc, result: digest.digest(doc, ['EcoRV', 'EcoRI']) };
  checkAll(blunt, E.explainDigest(blunt));
});

test('the writer refuses a number the result does not hold, so a wrong path cannot slip into a sentence', () => {
  assert.strictEqual(E.resolve({ a: { b: [{ c: 7 }] } }, 'a.b[0].c'), 7);
  assert.strictEqual(E.resolve({ a: 1 }, 'x.y'), undefined);
  const bad = { doc: { name: 'x', seq: '' }, result: { circular: true, perEnzyme: [{ name: 'EcoRI', sites: 'many' }], unknown: [], cuts: [], fragments: [{ length: 1 }], notes: [] } };
  assert.throws(() => E.explainDigest(bad), /cannot use doc\.seq\.length|cannot use result\.perEnzyme\[0\]\.sites/);
});

test('numbers that are not in the result are never written: a digest with no site mentions no size but the sequence length', () => {
  const ctx = { doc, result: digest.digest(doc, ['NotI']) };
  const nums = E.explainDigest(ctx).sentences.flatMap(s => numeralsIn(s));
  assert.deepStrictEqual([...new Set(nums)], [100, 0].filter(n => nums.includes(n)));
});

// ── construct ──
const L = filler(120, 3), R = filler(120, 4), stuffer = filler(60, 5), X = filler(40, 6), payload = filler(150, 7), Y = filler(40, 8);
const clean = s => s;
test('explainConstruct: a directional EcoRI and BamHI clone is described with the piece sizes and the product length from the result', () => {
  const E1 = enz.enzymesNamed(['EcoRI', 'BamHI']);
  const spec = {
    vector: { doc: fmt.makeDoc({ name: 'vec', seq: clean(L) + 'GAATTC' + stuffer + 'GGATCC' + clean(R), circular: true, features: [] }), enzymes: ['EcoRI', 'BamHI'] },
    insert: { doc: fmt.makeDoc({ name: 'ins', seq: clean(X) + 'GAATTC' + payload + 'GGATCC' + clean(Y), circular: false, features: [] }), enzymes: ['EcoRI', 'BamHI'] }
  };
  // only meaningful if the filler has no extra sites; check so the test says so rather than failing mysteriously
  for (const d of [spec.vector.doc, spec.insert.doc]) for (const e of E1) assert.strictEqual(enz.findSites(d.seq, d.circular, e).length, 1, 'filler must hold no extra ' + e.name + ' site');
  const result = C.restrictionClone(spec), ctx = { spec, result };
  const ex = E.explainConstruct(ctx);
  checkAll(ctx, ex);
  assert.strictEqual(result.products.length, 1);
  const len = result.products[0].seq.length;
  assert.match(ex.text, new RegExp('1 construct is possible: ' + len + ' bp \\(insert forward\\)'));
  assert.match(ex.text, /Only one direction of the insert fits/);
  assert.match(ex.text, /The vector gives 2 pieces/);
  assert.match(ex.text, /The insert gives 3 pieces/);
});

test('explainConstruct: ends that do not match make no construct and say so; one enzyme gives both directions', () => {
  const a = fmt.makeDoc({ name: 'a', seq: L + 'GAATTC' + R, circular: true, features: [] });
  const b = fmt.makeDoc({ name: 'b', seq: X + 'GGATCC' + payload + 'GGATCC' + Y, circular: false, features: [] });
  const mism = { spec: { vector: { doc: a, enzymes: ['EcoRI'] }, insert: { doc: b, enzymes: ['BamHI'] } } };
  mism.result = C.restrictionClone(mism.spec);
  const ex = E.explainConstruct(mism);
  checkAll(mism, ex);
  assert.match(ex.text, /cannot be joined/);
  const same = fmt.makeDoc({ name: 'c', seq: X + 'GAATTC' + payload + 'GAATTC' + Y, circular: false, features: [] });
  const both = { spec: { vector: { doc: a, enzymes: ['EcoRI'] }, insert: { doc: same, enzymes: ['EcoRI'] } } };
  both.result = C.restrictionClone(both.spec);
  const ex2 = E.explainConstruct(both);
  checkAll(both, ex2);
  assert.match(ex2.text, /2 constructs are possible/); assert.match(ex2.text, /either direction/);
  assert.match(ex2.text, /close up again without the insert/);
});
