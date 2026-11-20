// Wave 2 slice A, S13: the effect of a change on a coding feature. Worked by hand on one small gene.
//   Record  GG ATG GCC GAT TGG TAA CC  : the CDS is bases 2..14 (0-based, 2 to 17 half open), two flanking bases each side.
//   Codons  ATG M, GCC A, GAT D, TGG W, TAA stop. Record positions: ATG 2-4, GCC 5-7, GAT 8-10, TGG 11-13, TAA 14-16.
const test = require('node:test');
const assert = require('node:assert');
const V = require('../app/js/core/variant.js');
const dna = require('../app/js/core/dna.js');
const R = require('../app/js/core/readers.js');

const SEQ = 'GGATGGCCGATTGGTAACC';
const cds = (strand, seq) => ({ id: 1, type: 'CDS', name: 'g', strand, locations: [{ from: 2, to: 17, strand }], qualifiers: {}, color: null });
const doc = (seq, f) => ({ name: 't', molecule: 'DNA', seq, circular: false, features: [f], primers: [], meta: {} });
const F = cds(1);
const D = doc(SEQ, F);
const ef = (pos, ref, alt, d, f) => V.effect(d || D, f || F, { pos, ref, alt });

test('worked example: the unchanged gene reads M A D W stop', () => {
  assert.strictEqual(ef(5, 'G', 'G').consequence, 'synonymous_variant');       // no change at all
  assert.strictEqual(ef(5, 'G', 'G').region, 'none');
  assert.strictEqual(require('../app/js/core/gencode.js').translateCds(D, F).protein, 'MADW*');
});

test('synonymous: GCC to GCT is still Ala (p.Ala2=)', () => {
  const e = ef(7, 'C', 'T');
  assert.deepStrictEqual([e.consequence, e.refCodon, e.altCodon, e.hgvs, e.cdsPos, e.aaPos], ['synonymous_variant', 'GCC', 'GCT', 'p.Ala2=', 6, 2]);
});
test('missense: GCC to GTC is Val (p.Ala2Val)', () => {
  const e = ef(6, 'C', 'T');
  assert.deepStrictEqual([e.consequence, e.refAa, e.altAa, e.hgvs, e.so], ['missense_variant', 'A', 'V', 'p.Ala2Val', 'SO:0001583']);
  assert.match(V.SO_STATUS, /^verified 2026-11-18/);
});
test('stop gained: TGG to TGA at the third base of codon 4 (p.Trp4Ter)', () => {
  const e = ef(13, 'G', 'A');
  assert.deepStrictEqual([e.consequence, e.hgvs, e.newProtein], ['stop_gained', 'p.Trp4Ter', 'MAD**']);
});
test('start lost: ATG to GTG is not a start codon of table 1, so the start is lost; ATG to TTG still starts', () => {
  assert.strictEqual(ef(2, 'A', 'G').consequence, 'start_lost');
  assert.strictEqual(ef(2, 'A', 'T').consequence, 'missense_variant');             // TTG is a start codon in table 1, and Leu is not Met
});
test('stop lost: TAA to TAC reads on as Tyr (p.Ter5Tyrext)', () => {
  const e = ef(16, 'A', 'C');
  assert.deepStrictEqual([e.consequence, e.hgvs], ['stop_lost', 'p.Ter5Tyrext']);
});
test('a stop changed to another stop is synonymous', () => {
  assert.strictEqual(ef(16, 'A', 'G').consequence, 'synonymous_variant');           // TAA to TAG
});
test('frameshift: one base deleted or inserted, in-frame: three', () => {
  const del = ef(6, 'C', '');
  assert.strictEqual(del.consequence, 'frameshift_variant');
  // coding ATGGCCGATTGGTAA with the C at record position 6 removed: ATG GCG ATT GGT AA -> M A I G
  assert.strictEqual(del.newProtein, 'MAIG');
  assert.match(del.hgvs, /^p\.[A-Z][a-z]{2}\d+fs$/);
  assert.strictEqual(ef(8, '', 'T').consequence, 'frameshift_variant');
  const ins = ef(8, '', 'GGG');
  assert.strictEqual(ins.consequence, 'inframe_insertion');
  assert.strictEqual(ins.newProtein, 'MAGDW*', 'GGG goes in before GAT, so Gly is added');
  assert.strictEqual(ef(8, 'GAT', '').consequence, 'inframe_deletion');
  assert.strictEqual(ef(8, 'GAT', '').newProtein, 'MAW*');
  assert.strictEqual(ef(8, 'GAT', 'CCCCCC').consequence, 'inframe_indel');
});
test('a VCF-style change with an anchor base is trimmed to the same thing', () => {
  assert.deepStrictEqual(V.trim({ pos: 7, ref: 'C', alt: 'CGGG' }), { pos: 8, ref: '', alt: 'GGG' });
  assert.strictEqual(ef(7, 'C', 'CGGG').consequence, 'inframe_insertion');
  assert.deepStrictEqual(V.trim({ pos: 5, ref: 'GCC', alt: 'GTC' }), { pos: 6, ref: 'C', alt: 'T' });
});
test('a wrong "now" base is reported, outside the feature and before codon_start are not classified', () => {
  const e = ef(6, 'G', 'T');
  assert.strictEqual(e.refMatches, false); assert.ok(e.notes.some(n => /not the bases in the sequence/.test(n)));
  assert.strictEqual(ef(0, 'G', 'T').consequence, 'outside');
  assert.throws(() => V.effect(D, F, { pos: 99, ref: 'A', alt: 'T' }), /outside the sequence/);
  assert.throws(() => V.effect(D, F, { pos: 3, ref: 'T', alt: 'Z' }), /A, C, G, T and N/);
  const f2 = Object.assign({}, F, { qualifiers: { codon_start: ['2'] } });
  assert.strictEqual(V.effect(D, f2, { pos: 2, ref: 'A', alt: 'C' }).consequence, 'outside');
});
test('minus strand: the same gene on the other strand gives the same consequences', () => {
  const rc = dna.reverseComplement(SEQ), n = SEQ.length;
  const f = { id: 1, type: 'CDS', name: 'g', strand: -1, locations: [{ from: n - 17, to: n - 2, strand: -1 }], qualifiers: {}, color: null };
  const d = doc(rc, f);
  const mapPos = p => n - 1 - p;
  // top-strand change at record position p becomes the complement base at n-1-p
  const comp = b => dna.complement(b);
  for (const [p, ref, alt, want] of [[7, 'C', 'T', 'synonymous_variant'], [6, 'C', 'T', 'missense_variant'], [13, 'G', 'A', 'stop_gained'], [2, 'A', 'G', 'start_lost'], [16, 'A', 'C', 'stop_lost']]) {
    const e = V.effect(d, f, { pos: mapPos(p), ref: comp(ref), alt: comp(alt) });
    assert.strictEqual(e.consequence, want, 'position ' + p);
    assert.strictEqual(e.hgvs, ef(p, ref, alt).hgvs);
  }
  const del = V.effect(d, f, { pos: mapPos(6), ref: comp('C'), alt: '' });
  assert.strictEqual(del.newProtein, 'MAIG');
  assert.strictEqual(V.effect(d, f, { pos: mapPos(7) + 1, ref: '', alt: dna.reverseComplement('GGG') }).consequence, 'inframe_insertion');
});

// a gene with an intron: exon 1 = ATGGC (0..5), intron GTAAGT (5..11), exon 2 = CTAAA (11..16)
const SPL = 'ATGGC' + 'GTAAGT' + 'CTAAA';
const JF = { id: 1, type: 'CDS', name: 'j', strand: 1, locations: [{ from: 0, to: 5, strand: 1 }, { from: 11, to: 16, strand: 1 }], qualifiers: {}, color: null };
const JD = doc(SPL, JF);
test('spliced gene: a change in exon 2 is placed in the joined coding sequence; the intron and the join are not classified as protein changes', () => {
  // coding ATG GCC TAA A: the third base of codon 2 (GC|C) is the first base of exon 2, record position 11
  const e = V.effect(JD, JF, { pos: 11, ref: 'C', alt: 'T' });
  assert.deepStrictEqual([e.consequence, e.refCodon, e.altCodon, e.cdsPos], ['synonymous_variant', 'GCC', 'GCT', 6]);
  assert.ok(e.notes.some(n => /split across a join/.test(n)));
  assert.strictEqual(V.effect(JD, JF, { pos: 7, ref: 'A', alt: 'C' }).consequence, 'intron');
  assert.strictEqual(V.effect(JD, JF, { pos: 4, ref: 'CG', alt: 'AA' }).consequence, 'spans_junction');
  assert.strictEqual(V.effect(JD, JF, { pos: 5, ref: '', alt: 'A' }).consequence, 'spans_junction', 'an insertion exactly at a join');
  // the T of TAA (coding offset 6, record position 12) to A gives AAA, so the stop is lost
  assert.strictEqual(V.effect(JD, JF, { pos: 12, ref: 'T', alt: 'A' }).consequence, 'stop_lost');
});

test('effectsOnDoc lists only the coding features a change touches; fromVcf converts positions and skips what it cannot', () => {
  const list = V.effectsOnDoc(D, { pos: 6, ref: 'C', alt: 'T' });
  assert.strictEqual(list.length, 1); assert.strictEqual(list[0].effect.consequence, 'missense_variant');
  assert.strictEqual(V.effectsOnDoc(D, { pos: 0, ref: 'G', alt: 'T' }).length, 0);
  const vcf = R.parseVcf(['##fileformat=VCFv4.3', '#CHROM\tPOS\tID\tREF\tALT\tQUAL\tFILTER\tINFO', 'c\t7\trs9\tC\tT,<DEL>\t.\t.\t.', 'other\t1\t.\tA\tT\t.\t.\t.'].join('\n'));
  const { variants, skipped } = V.fromVcf(vcf.records, 'c');
  assert.deepStrictEqual(variants, [{ pos: 6, ref: 'C', alt: 'T', id: 'rs9', source: 'vcf' }]);
  assert.strictEqual(skipped.length, 2);
  assert.strictEqual(V.effect(D, F, variants[0]).consequence, 'missense_variant');
});
