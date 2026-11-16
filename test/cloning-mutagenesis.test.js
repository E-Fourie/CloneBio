// Wave 1 spec 04, C11: mutagenesis method picker, primers for each method, deletions, insertions, saturation wizard.
const test = require('node:test');
const assert = require('node:assert');
const M = require('../app/js/core/mutagenesis.js');
const D = require('../app/js/core/degenerate.js');
const dna = require('../app/js/core/dna.js');
const rc = dna.reverseComplement;

// a fixed 600 bp test plasmid (a small deterministic generator, no clock and no Math.random)
function plasmid() {
  let a = 12345, s = '';
  for (let i = 0; i < 600; i++) { a = (a * 1103515245 + 12345) & 0x7fffffff; s += 'ACGT'[Math.floor((a / 0x7fffffff) * 4)]; }
  return s;
}
const SEQ = plasmid(), DOC = { name: 'test', seq: SEQ, circular: true };
const rotation = (a, b) => a.length === b.length && (a + a).includes(b);
const circSlice = (s, from, to) => (to > from ? s.slice(from, to) : s.slice(from) + s.slice(0, to));

test('apply: substitution, deletion and insertion change the sequence by hand-checkable amounts', () => {
  assert.strictEqual(M.apply('AAACCCGGG', { type: 'substitution', from: 3, to: 6, replacement: 'TTT' }), 'AAATTTGGG');
  assert.strictEqual(M.apply('AAACCCGGG', { type: 'deletion', from: 3, to: 6 }), 'AAAGGG');
  assert.strictEqual(M.apply('AAACCCGGG', { type: 'insertion', at: 3, insert: 'tt' }), 'AAATTCCCGGG');
  assert.throws(() => M.apply('AAA', { type: 'deletion', from: 2, to: 9 }), /inside the sequence/);
  assert.throws(() => M.apply('AAA', { type: 'insertion', at: 1, insert: '' }), /Enter the bases/);
});

test('picker: a one-codon substitution prefers the complementary pair; a deletion prefers back-to-back; a long insertion prefers inverse', () => {
  const sub = M.chooseMethod({ type: 'substitution', from: 100, to: 103, replacement: 'GGG' }, { circular: true });
  assert.strictEqual(sub[0].method, 'overlapping');
  const del = M.chooseMethod({ type: 'deletion', from: 100, to: 110 }, { circular: true });
  assert.strictEqual(del[0].method, 'back-to-back');
  const ins = M.chooseMethod({ type: 'insertion', at: 100, insert: 'A'.repeat(80) }, { circular: true });
  assert.strictEqual(ins[0].method, 'inverse');
  assert.strictEqual(sub[sub.length - 1].method, 'single-primer');
  for (const list of [sub, del, ins]) { assert.strictEqual(list.length, 4); assert.ok(list.every(m => m.reasons.length > 0)); }
});

test('picker: on a linear template the complementary pair wins and the circle methods say why they do not fit', () => {
  const r = M.chooseMethod({ type: 'substitution', from: 100, to: 103, replacement: 'GGG' }, { circular: false });
  assert.strictEqual(r[0].method, 'overlapping');
  assert.ok(r.filter(x => x.method !== 'overlapping').every(x => x.cautions.some(c => /linear/.test(c))));
});

test('back-to-back deletion of bases 100 to 110: forward starts at base 110, reverse ends at base 100, product is 10 shorter', () => {
  const d = M.design(DOC, { type: 'deletion', from: 100, to: 110 }, { method: 'back-to-back' });
  const [f, r] = d.primers;
  assert.ok(SEQ.startsWith(f.seq, 110), 'forward primer anneals starting at base 110');
  assert.strictEqual(f.site[0], 110);
  assert.strictEqual(r.site[1], 100);
  assert.strictEqual(r.seq, rc(SEQ.slice(r.site[0], 100)));
  assert.strictEqual(d.productLength, SEQ.length - 10);
  assert.strictEqual(d.delta, -10);
  assert.strictEqual(d.circularise, 'ligation');
  assert.ok(f.phosphorylate && r.phosphorylate);
  assert.ok(f.tm >= 60 && r.tm >= 60);
});

test('back-to-back substitution: the new bases are the forward primer tail; amplicon closed up equals the mutated plasmid', () => {
  const ch = { type: 'substitution', from: 200, to: 203, replacement: 'TAG' };
  const d = M.design(DOC, ch, { method: 'back-to-back' });
  const [f, r] = d.primers;
  assert.ok(f.seq.startsWith('TAG'));
  const amplicon = f.tail + circSlice(SEQ, 203, 200) + rc(r.tail);
  assert.ok(rotation(amplicon, M.apply(SEQ, ch)));
  assert.strictEqual(d.product, M.apply(SEQ, ch));
});

test('a long insertion is split across the two tails (never truncated) and the joined product has all of it, in order', () => {
  const ins = 'ATGCCGTTAGGCATCGATCGGATTCGCGATATCGGCTAGCTAGGATC';  // 47 bases, over the tail limit of 30
  const ch = { type: 'insertion', at: 300, insert: ins };
  const d = M.design(DOC, ch, { method: 'back-to-back' });
  const [f, r] = d.primers;
  assert.ok(f.tail.length > 0 && r.tail.length > 0);
  assert.strictEqual(f.tail.length + r.tail.length, ins.length);
  const amplicon = f.tail + circSlice(SEQ, 300, 300) + rc(r.tail);
  const joined = amplicon;                       // ends abut (ligation): the whole circle is this string
  assert.ok(rotation(joined, M.apply(SEQ, ch)));
  assert.ok(d.notes.some(n => /split between the two/.test(n)));
});

test('inverse PCR with an insertion of 15 or more bases: both tails carry it whole, so the ends share it', () => {
  const ins = 'GGATCCGAATTCGCGGCCGCATTAGC';
  const ch = { type: 'insertion', at: 150, insert: ins };
  const d = M.design(DOC, ch, { method: 'inverse' });
  const [f, r] = d.primers;
  assert.strictEqual(d.circularise, 'overlap');
  assert.strictEqual(f.tail, ins);
  assert.strictEqual(r.tail, rc(ins));
  const amplicon = f.tail + circSlice(SEQ, 150, 150) + rc(r.tail);
  assert.ok(amplicon.startsWith(ins) && amplicon.endsWith(ins));
  assert.ok(rotation(amplicon.slice(0, amplicon.length - ins.length), M.apply(SEQ, ch)));
  assert.ok(!f.phosphorylate);
});

test('inverse PCR for a short change falls back to ligation and says so when overlap was asked for', () => {
  const d = M.design(DOC, { type: 'insertion', at: 150, insert: 'GAATTC' }, { method: 'inverse', circularise: 'overlap' });
  assert.strictEqual(d.circularise, 'ligation');
  assert.ok(d.warnings.some(w => /too short/.test(w)));
});

test('overlapping pair: forward is left flank + change + right flank, reverse is its reverse complement, flanks match the template', () => {
  const ch = { type: 'substitution', from: 250, to: 253, replacement: 'NNK' };
  const d = M.design(DOC, ch, { method: 'overlapping' });
  const [f, r] = d.primers;
  assert.strictEqual(r.seq, rc(f.seq));
  assert.strictEqual(f.seq, f.left + 'NNK' + f.right);
  assert.ok(SEQ.slice(0, 250).endsWith(f.left));
  assert.ok(SEQ.slice(253).startsWith(f.right));
  assert.ok(f.tm >= 60 - 3 && f.left.length >= 12 && f.right.length >= 12);
  assert.ok(f.degenerate);
  assert.ok(d.notes.some(n => /degenerate/.test(n)));
});

test('overlapping deletion joins the two flanks; single-primer returns one primer and says the yield is linear', () => {
  const d = M.design(DOC, { type: 'deletion', from: 100, to: 110 }, { method: 'overlapping' });
  assert.strictEqual(d.primers[0].seq, d.primers[0].left + d.primers[0].right);
  assert.strictEqual(d.productLength, SEQ.length - 10);
  const s = M.design(DOC, { type: 'substitution', from: 100, to: 103, replacement: 'GGG' }, { method: 'single-primer' });
  assert.strictEqual(s.primers.length, 1);
  assert.ok(s.notes.some(n => /linearly/.test(n)));
});

test('a very long insertion in a complementary pair warns about primer length', () => {
  const d = M.design(DOC, { type: 'insertion', at: 100, insert: 'ACGT'.repeat(15) }, { method: 'overlapping' });
  assert.ok(d.warnings.some(w => /long/.test(w)));
});

test('a change too close to the end of a linear template is refused in words, not with a crash', () => {
  assert.throws(() => M.design({ seq: SEQ, circular: false }, { type: 'deletion', from: 3, to: 8 }, { method: 'back-to-back' }), /too close to the end/);
});

test('saturation wizard: NNK at two codons; every expanded primer encodes only NNK amino acids at the codon, and the library maths is attached', () => {
  const cds = { from: 99, to: 300 };
  const s = M.saturation(DOC, { cds, codons: [1, 5], scheme: 'NNK' });
  assert.strictEqual(s.positions.length, 2);
  assert.strictEqual(s.positions[1].from, 99 + 12);
  const allowed = new Set(D.analyse('NNK').aas.concat(['*']));
  for (const pos of s.positions) {
    const d = pos.designs[0], f = d.primers[0];
    const offset = f.left.length;
    const variants = D.expandPrimer(f.seq);
    assert.strictEqual(variants.length, 32);
    const seen = new Set(variants.map(v => dna.CODON[v.slice(offset, offset + 3)]));
    assert.deepStrictEqual([...seen].sort(), [...allowed].sort());
    // every variant keeps the flanks exactly as the template has them
    assert.ok(variants.every(v => v.startsWith(f.left) && v.endsWith(f.right)));
    assert.strictEqual(pos.wildType, SEQ.slice(pos.from, pos.from + 3));
  }
  assert.strictEqual(s.library.variantsDna, 1024);
});

test('saturation on the reverse strand uses the reverse complement of the codon in top-strand coordinates', () => {
  const s = M.saturation(DOC, { cds: { from: 99, to: 300, strand: -1 }, codons: [1], scheme: 'NNK' });
  const pos = s.positions[0];
  assert.strictEqual(pos.from, 297);
  assert.strictEqual(pos.wildType, rc(SEQ.slice(297, 300)));
  assert.ok(pos.designs[0].primers[0].seq.includes('MNN'), 'NNK on the other strand reads MNN on the top strand');
});

test('saturation: mixtures give one design per component codon, and bad input is refused', () => {
  const s = M.saturation(DOC, { cds: { from: 99, to: 300 }, codons: [2], scheme: '22c' });
  assert.strictEqual(s.positions[0].designs.length, 3);
  assert.ok(s.notes[0].includes('12:9:1'));
  assert.throws(() => M.saturation(DOC, { cds: { from: 99, to: 301 }, codons: [1] }), /whole number of codons/);
  assert.throws(() => M.saturation(DOC, { cds: { from: 99, to: 300 }, codons: [99] }), /outside the coding sequence/);
});

test('design is repeatable', () => {
  const ch = { type: 'substitution', from: 200, to: 203, replacement: 'TAG' };
  assert.deepStrictEqual(M.design(DOC, ch, { method: 'overlapping' }), M.design(DOC, ch, { method: 'overlapping' }));
});
