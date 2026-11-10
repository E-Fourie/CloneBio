// Scenarios whose Tm outputs are frozen in test/fixtures/tm-regression.json (spec 04, section 9.1).
// Regenerate deliberately with: node test/helpers/tm-pins.js --write  (and say why in the commit message).
const fs = require('node:fs');
const path = require('node:path');
const P = require('../../app/js/core/primers.js');
const dna = require('../../app/js/core/dna.js');
const pcr = require('../../app/js/core/pcr.js');
const C = require('../../app/js/core/cloning.js');
const fmt = require('../../app/js/core/formats.js');

const OLIGOS = [
  'GTAAAACGACGGCCAGT', 'TAATACGACTCACTATAGGG', 'ACGTCAGTCAGGCTAGCTAC', 'ATTATAAATTTATAATAT', 'GCCGGCGCCGGGCGCCGC',
  'GAATTCGAATTC', 'CGCGAATTCGCG', 'ACGTACGT', 'CCATGGAGCTCAAGCTTGGATCCT', 'ATGCGTACGTTAGCCTAGGATCCAGTCAAT',
  'GAATTCGTAAAACGACGGCCAGT', 'CGTTGA'
];
const CONDS = [
  null,
  { mono: 20, mg: 3, dntp: 1, conc: 1000 },
  { mono: 50, mg: 1.5, dntp: 0.8, conc: 500 },
  { mono: 100, mg: 2, dntp: 0.4, conc: 200 },
  { mono: 50, mg: 0, dntp: 0, conc: 250 },
  { mono: 50, mg: 1.5, dntp: 0.6, conc: 50 }
];
function randomSeq(n, seed) {
  let x = seed >>> 0, s = '';
  for (let i = 0; i < n; i++) { x = (Math.imul(x, 1664525) + 1013904223) >>> 0; s += 'ACGT'[(x >>> 16) % 4]; }
  return s;
}
const doc = (name, seq, circular) => fmt.makeDoc({ name, seq, circular: !!circular, features: [] });
const num = x => (Number.isNaN(x) ? 'NaN' : x);      // JSON cannot hold NaN

function collect() {
  const out = {};
  out.oligos = OLIGOS.map(s => ({ seq: s, tms: CONDS.map(c => num(P.tm(s, c || undefined))) }));
  const base = 'GATCGGCTAGCTTAGGCATCGACGGATTCAGCTAGGACTTCAGGCTAAGCTTGCAGGATCCAGTCAAGTCATGCGGACTAGGT';   // 80 bases
  out.dnaFacts = {};
  for (const n of [8, 40, 69, 70, 71, 72, 80]) { const f = P.dnaFacts(base.slice(0, n)); out.dnaFacts[n] = { tm: num(f.tm), gc: f.gc, method: f.method }; }
  out.dnaFactsCond = (() => { const f = P.dnaFacts(base, { mono: 100, mg: 0, dntp: 0, conc: 250 }); return { tm: num(f.tm), method: f.method }; })();
  out.describe = P.describe('GTAAAACGACGGCCAGT').tm;

  const t = randomSeq(900, 5), d = doc('t', t, true);
  const rc = dna.reverseComplement;
  const f = t.slice(100, 122), r = rc(t.slice(400, 420));
  out.sites = { perfect: pcr.bindingSites(d, f).map(s => num(s.tm)), tailed: pcr.bindingSites(d, 'GGATCC' + f).map(s => [s.tail, num(s.tm)]) };
  const gapped = f.slice(0, 10) + (f[10] === 'A' ? 'C' : 'A') + f.slice(11);
  out.sites.gapped = pcr.bindingSites(d, gapped, { gapped: true }).map(s => [s.perfect, s.gapped === true, num(s.tm)]);
  out.pcr = pcr.pcr(d, [{ name: 'F', seq: f }, { name: 'R', seq: r }]).map(p => [num(p.fwd.site.tm), num(p.rev.site.tm)]);
  out.designPair = pcr.designPair(doc('u', randomSeq(2000, 13), false), { from: 500, to: 900 }, { targetTm: 60 }).map(p => [p.fwd.full, num(p.fwd.info.tm), num(p.rev.info.tm), p.size]);
  out.mutagenesis = {};
  for (const mode of ['back-to-back', 'overlap']) {
    const m = pcr.designMutagenesis(d, { from: 300, to: 303, replacement: 'GGG' }, { mode });
    out.mutagenesis[mode] = { tms: m.primers.map(p => num(p.tm)), flanks: m.primers.map(p => [num(p.tmLeft === undefined ? NaN : p.tmLeft), num(p.tmRight === undefined ? NaN : p.tmRight)]), seqs: m.primers.map(p => p.seq), warnings: m.warnings };
  }
  const vec = doc('vec', randomSeq(1500, 110), true), ins = doc('ins', randomSeq(800, 111), true);
  const ov = C.designOverlapPrimers([
    { doc: vec, from: 300, to: 1400, flip: false, mode: 'fixed', name: 'vector' },
    { doc: ins, from: 100, to: 500, flip: false, mode: 'pcr', name: 'insert' }], { overlap: 30 });
  out.cloning = { junctions: ov.junctions.map(j => [j.overlap, num(j.tm)]), primers: ov.pieces.filter(p => p.fwd).map(p => [p.fwd.seq, num(p.fwd.tm), p.rev.seq, num(p.rev.tm)]) };
  return out;
}
module.exports = { collect, OLIGOS, CONDS, randomSeq, doc, num };
if (require.main === module && process.argv.includes('--write')) {
  fs.writeFileSync(path.join(__dirname, '..', 'fixtures', 'tm-regression.json'), JSON.stringify(collect(), null, 1) + '\n');
  console.log('written');
}
