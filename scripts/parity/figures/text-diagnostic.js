'use strict';
// diagnostic: repeats and assemblyRisks on seeded sequences and designs.
module.exports = function ({ write, makeRng, load }) {
  const D = load('diagnostic'), fid = load('fidelity'), dna = load('dna');
  const { rnd, int, pick, randSeq } = makeRng(0xf16a15);
  const j = x => JSON.parse(JSON.stringify(x));
  const out = { limits: D.LIMITS, common: D.COMMON, repeats: [], risks: [] };
  // repeats
  const mk = (len, inverted) => {
    let s = randSeq(int(100, 400)); const w = randSeq(len);
    const ins = (x) => { const at = int(0, s.length); s = s.slice(0, at) + x + s.slice(at); };
    ins(w); ins(inverted ? dna.reverseComplement(w) : w);
    if (rnd() < 0.3) ins(w);
    return s;
  };
  const seqs = ['', 'ACGT', 'A'.repeat(70), 'ACGTTGCA'.repeat(12), 'ACGTN'.repeat(10) + 'acgtn'.repeat(10), 'ACGT'.repeat(40), 'GATTACA'.repeat(30)];
  for (let i = 0; i < 18; i++) seqs.push(mk(int(14, 40), rnd() < 0.4), randSeq(int(20, 500)));
  for (const seq of seqs) for (const [circular, k, max] of [[false, 20, 5], [true, 20, 3], [true, undefined, undefined], [false, 12, 10], [true, 8, 2]]) {
    if (rnd() < 0.75) continue;
    out.repeats.push({ seq, circular, k: k || 0, max: max || 0, out: D.repeats(seq, circular, k, max) });
  }
  // assemblyRisks
  const enzs = ['BsaI', 'BsmBI', 'EcoRI', 'BbsI', 'NoSuchEnzyme', 'SapI'];
  const sitesOf = { BsaI: 'GGTCTC', BsmBI: 'CGTCTC', EcoRI: 'GAATTC', BbsI: 'GAAGAC', SapI: 'GCTCTTC' };
  const seqWith = (n, ens) => { let s = randSeq(n); for (const e of ens) if (rnd() < 0.5) { const at = int(0, s.length); s = s.slice(0, at) + sitesOf[e] + s.slice(at); } return s; };
  const ohSets = [[], ['AATG', 'GCTT', 'TACT'], ['AATG', 'AATG'], ['AATG', 'CATT'], ['GATC', 'AATG'], ['AAT', 'AATG'], ['aatg', 'gctt', 'tact', 'ctca', 'ggag', 'cgct'], ['AATG', 'AAAA', 'AAAT', 'AATT', 'AAGT'], ['TTTT', 'TTTA', 'AAAC', 'AATA'], ['ACGT'], ['GCTG', 'CAGC']];
  const jt = [undefined, 30.2, 44.5, 45, 60, 12.4999, 44.99];
  for (let i = 0; i < 120; i++) {
    const spec = {};
    spec.method = pick(['golden', 'golden', 'overlap', 'restriction', 'ends', 'other', undefined]);
    const en = Array.from({ length: int(0, 3) }, () => pick(enzs));
    const r = rnd();
    if (r < 0.4) spec.enzymes = en; else if (r < 0.7) spec.enzyme = pick(enzs); else if (r < 0.8) { spec.enzymes = en; spec.enzyme = pick(enzs); } else if (r < 0.85) spec.enzymes = pick(enzs);
    if (rnd() < 0.85) { const big = rnd() < 0.05; spec.product = { seq: rnd() < 0.5 ? mk(int(20, 30), rnd() < 0.4) + (rnd() < 0.4 ? 'GC'.repeat(int(40, 90)) : '') + (rnd() < 0.3 ? 'AT'.repeat(int(40, 90)) : '') : (big ? randSeq(15200 + int(0, 800)) : seqWith(int(50, 600), en)), circular: rnd() < 0.5, name: 'p' }; if (rnd() < 0.1) spec.product.seq = spec.product.seq.toLowerCase(); }
    if (rnd() < 0.8) spec.parts = Array.from({ length: pick([0, 1, 2, 3, 7, 8]) }, (_, x) => ({ name: pick([undefined, '', 'part' + x]), seq: pick([undefined, '', seqWith(int(10, 400), en), randSeq(int(10, 60))]), pcr: rnd() < 0.6 }));
    if (rnd() < 0.7) spec.overhangs = pick(ohSets);
    if (rnd() < 0.7) spec.overlaps = Array.from({ length: int(0, 3) }, () => ({ overlap: pick([undefined, '', 'ACGT', randSeq(int(5, 30))]), tm: pick(jt), error: pick([undefined, '', 'no overlap found', 'x']) }));
    if (rnd() < 0.5) spec.endKinds = pick([[], ['blunt'], ['sticky', 'blunt'], ['sticky']]);
    if (rnd() < 0.4) spec.singleEnzyme = rnd() < 0.5;
    const s = j(spec);
    out.risks.push({ spec: s, out: D.assemblyRisks(s) });
  }
  write('tests/fixtures/parity-figures-diagnostic.json', out);
};
