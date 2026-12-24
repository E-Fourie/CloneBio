'use strict';
// variant: what a change does to a coding feature (single exon, joins, both strands, codon_start, other genetic codes, over the origin),
// effects on a whole document, trimming, and VCF records. The documents are stored once; each case points at one by index.
const path = require('node:path');
module.exports = function ({ run, write, makeRng, core, root }) {
  const V = require(path.join(core, 'variant.js'));
  const G = require(path.join(core, 'gencode.js'));
  const dna = require(path.join(core, 'dna.js'));
  write('data/genetic-codes.json', require(path.join(core, '..', 'data', 'genetic-codes.js')));
  const { rnd, int, pick, randSeq } = makeRng(0x7a41);
  const sense = () => { for (;;) { const c = randSeq(3, 'ACGT'); if (!['TAA', 'TAG', 'TGA'].includes(c)) return c; } };
  const orf = n => 'ATG' + Array.from({ length: n }, sense).join('') + pick(['TAA', 'TAG', 'TGA']);
  const rc = dna.reverseComplement;
  const cdsF = (locs, strand, q) => ({ type: 'CDS', name: 'c', locations: locs, strand, qualifiers: q || { codon_start: ['1'] } });

  const docs = [];
  const mk = (seq, features) => { docs.push({ seq, features }); return docs.length - 1; };

  // 1. plus, single exon
  for (let i = 0; i < 3; i++) { const pre = randSeq(int(5, 30), 'ACGT'), c = orf(int(6, 25)), post = randSeq(int(5, 30), 'ACGT'); mk(pre + c + post, [cdsF([{ from: pre.length, to: pre.length + c.length, strand: 1 }], 1), { type: 'gene', name: 'g', locations: [{ from: 0, to: 10, strand: 1 }], strand: 1 }]); }
  // 2. minus, single exon
  for (let i = 0; i < 3; i++) { const pre = randSeq(int(5, 30), 'ACGT'), c = orf(int(6, 25)), post = randSeq(int(5, 30), 'ACGT'); mk(pre + rc(c) + post, [cdsF([{ from: pre.length, to: pre.length + c.length, strand: -1 }], -1)]); }
  // 3. joins, both strands, with a codon split by the join
  for (let i = 0; i < 4; i++) {
    const parts = [orf(0).slice(0, 3) + randSeq(int(2, 20), 'ACGT'), randSeq(int(7, 20), 'ACGT'), randSeq(int(4, 18), 'ACGT') + 'TAA'];
    const intr = [randSeq(int(5, 15), 'ACGT'), randSeq(int(5, 15), 'ACGT')], pre = randSeq(8, 'ACGT'), post = randSeq(8, 'ACGT');
    const minus = i % 2 === 1;
    const exons = []; let seq = pre, at = pre.length;
    parts.forEach((p, k) => { const piece = minus ? rc(p) : p; exons.push({ from: at, to: at + p.length, strand: minus ? -1 : 1 }); seq += piece; at += p.length; if (k < 2) { seq += intr[k]; at += intr[k].length; } });
    seq += post;
    // a minus join in reading order lists the highest exon first, and the bases are in genomic order (each exon reverse-complemented in place)
    mk(seq, [cdsF(minus ? exons.slice().reverse() : exons, minus ? -1 : 1)]);
  }
  // 4. codon_start 2 and 3, other tables, a table that is not available, a bad value
  for (const [cs, tt] of [['2', undefined], ['3', undefined], ['1', '2'], ['1', '11'], ['1', '4'], ['1', '99'], ['1', 'abc'], ['x', undefined], ['9', undefined], ['0', '1']]) {
    const pre = randSeq(10, 'ACGT'), junk = randSeq(int(0, 2), 'ACGT'), c = junk + orf(int(6, 15)) + randSeq(2, 'ACGT'), q = { codon_start: [cs] };
    if (tt) q.transl_table = [tt];
    mk(pre + c + randSeq(10, 'ACGT'), [cdsF([{ from: 10, to: 10 + c.length, strand: 1 }], 1, q)]);
  }
  // 5. over the origin (plus and minus), no locations, no qualifiers, a lower-case record, a stop inside, strand only on the feature
  { const c = orf(10), n = c.length + 20, cut = int(10, c.length - 10), mid = randSeq(20, 'ACGT'); mk(c.slice(cut) + mid + c.slice(0, cut), [cdsF([{ from: n - cut, to: n - cut - 0 > 0 ? c.length - cut : 0, strand: 1 }], 1)]); }
  { const c = orf(10), cut = int(10, c.length - 10), mid = randSeq(20, 'ACGT'), n = c.length + 20; mk(rc(c).slice(cut) + mid + rc(c).slice(0, cut), [cdsF([{ from: n - cut, to: c.length - cut, strand: -1 }], -1)]); }
  mk('ACGTACGT', [{ type: 'CDS', locations: [], strand: 1 }]); mk('ACGTACGTACGTACGT', [{ type: 'CDS', locations: [{ from: 0, to: 12 }], strand: -1 }]); mk('ACGTACGTACGTACGT', [{ type: 'CDS', locations: [{ from: 0, to: 12, strand: 1 }] }]);
  { const c = orf(12).toLowerCase(); mk('aa' + c + 'cc', [cdsF([{ from: 2, to: 2 + c.length, strand: 1 }], 1)]); }
  { const c = 'ATG' + 'GCT' + 'TAA' + 'GCT' + 'TGA'; mk('CC' + c, [cdsF([{ from: 2, to: 2 + c.length, strand: 1 }], 1)]); }
  { const c1 = orf(8), c2 = orf(8), seq = 'AA' + c1 + 'GG' + rc(c2) + 'TT'; mk(seq, [cdsF([{ from: 2, to: 2 + c1.length, strand: 1 }], 1), cdsF([{ from: 4 + c1.length, to: 4 + c1.length + c2.length, strand: -1 }], -1)]); }
  write('tests/fixtures/parity-align-variant-docs.json', docs);

  // ── effect ──
  const cases = [];
  const effect = (di, fi, variant, table) => cases.push(Object.assign({ di, fi, variant, table }, run(() => V.effect(docs[di], docs[di].features[fi], variant, table === undefined ? undefined : { table }))));
  const other = b => pick('ACGT'.split('').filter(x => x !== b));
  docs.forEach((doc, di) => doc.features.forEach((f, fi) => {
    if (f.type !== 'CDS' || !f.locations.length) { if (f.type === 'CDS') effect(di, fi, { pos: 1, ref: doc.seq[1], alt: 'T' }); return; }
    const locs = f.locations, lo = Math.min(...locs.map(l => l.from)), hi = Math.max(...locs.map(l => l.to)), n = doc.seq.length;
    const cds = G.cdsSequence(doc, f), s0 = doc.seq;
    const sub = (pos, table) => { if (pos < 0 || pos >= n) return; const ref = s0[pos].toUpperCase(), alt = other(ref); effect(di, fi, { pos, ref, alt }, table); };
    // targeted: every change to the bases of the first and last codons, and the first bases of a few others
    for (const k of [0, 1, 2, cds.seq.length - 3, cds.seq.length - 1, 4]) { const g = G.cdsToGenomic(cds, k); if (g) { sub(g.pos); if (k < 3) sub(g.pos); } }
    // random: substitutions, multi-base changes, insertions, deletions, with and without an anchor base, inside and around the feature
    for (let i = 0; i < 12; i++) {
      const pos = Math.max(0, Math.min(n - 1, int(lo - 6, hi + 5))), kind = pick(['sub', 'sub', 'mnv', 'ins', 'del', 'indel']);
      let ref = '', alt = '', p = pos;
      const len = Math.min(int(1, 5), n - p);
      if (kind === 'sub') { ref = s0[p]; alt = other(ref.toUpperCase()); }
      else if (kind === 'mnv') { ref = s0.slice(p, p + len); alt = randSeq(ref.length, 'ACGT'); }
      else if (kind === 'ins') { alt = randSeq(int(1, 7), 'ACGT'); }
      else if (kind === 'del') { ref = s0.slice(p, p + len); }
      else { ref = s0.slice(p, p + len); alt = randSeq(int(1, 7), 'ACGT'); }
      if (rnd() < 0.3 && p > 0 && kind !== 'sub') { ref = s0[p - 1] + ref; alt = s0[p - 1] + alt; p -= 1; }       // a VCF-style anchor base
      if (rnd() < 0.08) ref = randSeq(ref.length, 'ACGT');                                                          // the written "now" bases are wrong
      if (rnd() < 0.05) { ref = ref.toLowerCase(); alt = alt.toLowerCase(); }
      effect(di, fi, { pos: p, ref, alt }, i % 4 === 0 ? pick([2, 11, 4, 1]) : undefined);
    }
  }));
  // no change, errors, a table that is not there
  const d0 = 0, f0 = docs[0].features[0], p0 = f0.locations[0].from;
  effect(d0, 0, { pos: p0, ref: 'A', alt: 'A' }); effect(d0, 0, { pos: p0, ref: '', alt: '' }); effect(d0, 0, { pos: p0, ref: 'AC', alt: 'AC' });
  effect(d0, 0, { pos: p0, ref: 'X', alt: 'A' }); effect(d0, 0, { pos: p0, ref: 'A', alt: 'U' }); effect(d0, 0, { pos: -1, ref: 'A', alt: 'C' }); effect(d0, 0, { pos: 1.5, ref: '', alt: 'C' });
  effect(d0, 0, { pos: 99999, ref: '', alt: 'C' }); effect(d0, 0, { pos: docs[0].seq.length - 1, ref: docs[0].seq.slice(-1), alt: 'AA' }); effect(d0, 0, { pos: docs[0].seq.length, ref: '', alt: 'A' });
  effect(d0, 0, { pos: p0 + 3, ref: docs[0].seq[p0 + 3], alt: 'N' }, 99); effect(d0, 0, { pos: p0 + 3, ref: docs[0].seq[p0 + 3], alt: 'N' }, 5); effect(d0, 0, { pos: p0 + 3, ref: docs[0].seq[p0 + 3], alt: 'N' }, 0);
  effect(d0, 0, {}); effect(d0, 0, { pos: 0 }); effect(d0, 0, { pos: p0 + 3, alt: 'T' }); effect(d0, 0, { pos: p0 + 3, ref: docs[0].seq[p0 + 3] });
  write('tests/fixtures/parity-align-variant-effect.json', cases);

  // ── effectsOnDoc, trim, VCF ──
  const misc = [];
  docs.forEach((doc, di) => { for (let i = 0; i < 3; i++) { const pos = int(0, doc.seq.length - 1), ref = doc.seq[pos], v = { pos, ref, alt: other(ref.toUpperCase()) }; misc.push(Object.assign({ fn: 'effectsOnDoc', di, variant: v }, run(() => V.effectsOnDoc(doc, v)))); } });
  misc.push(Object.assign({ fn: 'effectsOnDoc', di: 0, variant: { pos: -3, ref: 'A', alt: 'C' } }, run(() => V.effectsOnDoc(docs[0], { pos: -3, ref: 'A', alt: 'C' }))));
  misc.push(Object.assign({ fn: 'effectsOnDoc', di: 0, variant: { pos: 12, ref: '', alt: 'GG' }, table: 99 }, run(() => V.effectsOnDoc(docs[0], { pos: 12, ref: '', alt: 'GG' }, { table: 99 }))));
  const tr = (pos, ref, alt) => misc.push(Object.assign({ fn: 'trim', variant: { pos, ref, alt } }, run(() => V.trim({ pos, ref, alt }))));
  tr(5, 'A', 'A'); tr(5, 'AC', 'AG'); tr(5, 'ACG', 'AG'); tr(5, 'AG', 'ACG'); tr(5, '', ''); tr(5, 'a', 'g'); tr(5, undefined, 'AC'); tr(5, 'ACGT', 'ACT'); tr(0, 'CAT', 'CT'); tr(7, 'GGG', 'GG'); tr(7, 'GG', 'GGG');
  for (let i = 0; i < 30; i++) { const a = randSeq(int(0, 6), 'ACGT'), mid = randSeq(int(0, 3), 'ACGT'), b = randSeq(int(0, 3), 'ACGT'), pre = randSeq(int(0, 3), 'ACGT'), suf = randSeq(int(0, 3), 'ACGT'); tr(int(0, 20), pre + a + suf, pre + mid + b + suf); }
  const rec = (chrom, pos, ref, alts, id) => ({ chrom, pos, ref, id: id || [], alt: alts.map(a => (typeof a === 'string' ? { kind: a.startsWith('<') ? 'symbolic' : a === '*' ? 'star' : a.includes('[') || a.includes(']') ? 'breakend' : 'sequence', text: a } : a)) });
  const vcf = [rec('chr1', 100, 'A', ['G']), rec('chr1', 101, 'AC', ['A', 'ACC', '<DEL>']), rec('chr2', 5, 'T', ['C'], ['rs1']), rec('chr1', 7, 'G', ['*', 'T'], ['a', 'b']), rec('chr1', 9, 'G', ['G]chr2:5]']), rec('chr1', 11, 'G', []), rec('chr1', 12, 'C', ['T'], [''])];
  for (const chrom of [undefined, 'chr1', 'chr2', 'chr3', '']) misc.push(Object.assign({ fn: 'fromVcf', records: vcf, chrom }, run(() => V.fromVcf(vcf, chrom))));
  misc.push(Object.assign({ fn: 'fromVcf', records: [], chrom: 'x' }, run(() => V.fromVcf([], 'x'))));
  misc.push({ fn: 'consts', out: { SO: V.SO, SO_STATUS: V.SO_STATUS } });
  write('tests/fixtures/parity-align-variant-misc.json', misc);
};
