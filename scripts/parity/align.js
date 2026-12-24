// Parity fixtures for the `align` group: align, phylo, contig, variant, tracks, trace-qc, fastqreport, repstats, logo, compare.
// Each module writes its own fixtures (tests/fixtures/parity-align-*.json), plus the BLOSUM62 and genetic-code tables under data/.
// Every case records either the JS result (`out`) or the JS error message (`err`), so the Rust has to fail the same way.
'use strict';
const fs = require('node:fs');
const path = require('node:path');

module.exports = function (ctx) {
  const { makeRng, core, root } = ctx;
  // The fixtures of this group are kept under a size budget (about 1.5 MB in all). A file over its budget is thinned: the first
  // cases (the hand-made ones, written first) are all kept, and the random cases after them are kept at a regular stride.
  const BUDGET = { logo: 110e3, 'fastq-summary': 80e3, 'phylo-scene': 80e3, pairwise: 100e3, 'compare.json': 90e3, 'phylo-parse': 50e3, 'contig-assemble': 60e3, 'variant-effect': 70e3, 'trace-edit': 50e3, misc: 60e3, 'contig-verify': 60e3, multi: 50e3, 'fastq-barcodes': 50e3, 'phylo-nj': 40e3, 'fastq-csv': 35e3, 'phylo-distances': 35e3, 'phylo-paths': 30e3, 'phylo-midpoint': 25e3, 'contig-plan': 50e3, tracks: 25e3, blocks: 12e3 };
  const budgetOf = name => { for (const k of Object.keys(BUDGET)) if (name.includes(k)) return BUDGET[k]; return Infinity; };
  const thin = (arr, budget, name) => {
    const sizes = arr.map(c => JSON.stringify(c).length + 1);
    let head = Math.min(arr.length, Math.max(20, Math.floor(arr.length / 4)));
    // banded alignments (the rare path), and the error cases of the aligner itself, are always kept
    const must = c => !!c && (!!(c.out && c.out.banded) || (c.err !== undefined && /pairwise|multi|align-misc/.test(name)));
    const keep = (i, k) => i < head || (i - head) % k === 0 || must(arr[i]);
    const total = k => { let t = 2; arr.forEach((_, i) => { if (keep(i, k)) t += sizes[i]; }); return t; };
    let k = 1;
    for (;;) {
      while (total(k) > budget && k < 64) k++;
      if (total(k) <= budget || head <= 8) break;
      head = Math.max(8, Math.floor(head / 2)); k = 1;      // the kept head alone is too big: keep less of it
    }
    return arr.filter((_, i) => keep(i, k));
  };
  const rawWrite = ctx.write;
  const write = (name, data) => rawWrite(name, Array.isArray(data) && name.startsWith('tests/fixtures/parity-align-') && !name.includes('traces') && !name.includes('docs') ? thin(data, budgetOf(name), name) : data);
  ctx = Object.assign({}, ctx, { write });
  const A = require(path.join(core, 'align.js'));
  write('data/blosum62.json', require(path.join(core, '..', 'data', 'blosum62.js')));

  const run = f => { try { return { out: f() }; } catch (e) { return { err: e.message }; } };
  const R = makeRng(0xa11c);
  const { rnd, int, pick, randSeq } = R;
  const PROT = 'ACDEFGHIKLMNPQRSTVWY';
  // a copy with substitutions, insertions and deletions
  const mutate = (s, rate, al = 'ACGT') => { let o = ''; for (const c of s) { const r = rnd(); if (r < rate / 3) continue; else if (r < 2 * rate / 3) o += c + pick(al.split('')); else if (r < rate) o += pick(al.split('')); else o += c; } return o; };

  // ── pairwise ──
  const pw = [];
  const add = (a, b, opts, fn = 'pairwise') => pw.push(Object.assign({ fn, a, b, opts }, run(() => A[fn](a, b, opts))));
  // Biopython's scores (test/fixtures/align-biopython.json)
  for (const c of require(path.join(root, 'test', 'fixtures', 'align-biopython.json'))) add(c.a, c.b, { mode: c.mode, molecule: c.mol });
  // edge cases and errors
  add('', 'ACGT', {}); add('ACGT', '', {}); add('', '', { mode: 'local' });
  add('A', 'A', {}); add('A', 'C', {}); add('A', 'C', { mode: 'local' }); add('A', 'C', { mode: 'overlap' });
  add('acgtn', 'ACGTN', {}); add('RYSWKMBDHVN', 'ACGTACGTACG', {}); add('ACGU-*X', 'ACGT', { mode: 'overlap' });
  add('MKV*', 'MKVA', { molecule: 'protein' }); add('MKVBZXJ', 'MKVLLL', { molecule: 'protein', mode: 'local' });
  add('héllo', 'hello', {}); add('ACGT'.repeat(5), 'ACGT'.repeat(5), { gapOpen: 0, gapExtend: 0 });
  add('AAAAAAAAAA', 'AAAAA', { gapOpen: 1, gapExtend: 1 }); add('AAAAAAAAAA', 'AAAAA', { mode: 'overlap' }); add('AAAAA', 'AAAAAAAAAA', { mode: 'local' });
  add('ACGT', 'TGCA', { mode: 'local' }); add('ACGT', 'TGCA', { match: 1, mismatch: -1 }); add('ACGTACGT', 'ACGACGT', { match: 2, mismatch: -3, gapOpen: 4, gapExtend: 1 });
  // random DNA and protein in every mode, with a spread of gap costs and scores
  for (let i = 0; i < 260; i++) {
    const mode = pick(['global', 'local', 'overlap']), prot = i % 4 === 3, al = prot ? PROT : 'ACGT';
    const base = randSeq(int(1, 70), al);
    let other = rnd() < 0.7 ? mutate(base, rnd() * 0.5, al) : randSeq(int(1, 70), al);
    if (!other) other = 'A';
    let a = base, b = other;
    if (mode === 'overlap' && rnd() < 0.6) { a = randSeq(int(0, 20), al) + base + randSeq(int(0, 20), al); b = base.slice(int(0, base.length >> 1)); if (!b) b = 'A'; }
    if (!prot && i % 9 === 0) { a = a.replace(/./g, c => (rnd() < 0.15 ? pick('RYSWKMBDHVN'.split('')) : c)); }
    if (i % 11 === 0) a = a.toLowerCase();
    const opts = { mode, molecule: prot ? 'protein' : 'DNA' };
    if (i % 3 === 0) Object.assign(opts, { gapOpen: pick([0, 1, 2, 5, 10, 12]), gapExtend: pick([0, 0.5, 1, 2, 3]) });
    if (i % 5 === 0 && !prot) Object.assign(opts, { match: pick([1, 2, 5, 10]), mismatch: pick([-1, -3, -4, -10]) });
    add(a, b, opts);
    if (i % 4 === 0) add(a, b, opts, 'pairwiseReference');
  }
  // the banded path: forced on short sequences (exactCells small), and a few that are large enough to trigger it unforced
  for (let i = 0; i < 40; i++) {
    const prot = i % 5 === 4, al = prot ? PROT : 'ACGT', mode = pick(['global', 'local', 'overlap']);
    const n = int(prot ? 60 : 120, prot ? 200 : 500), base = randSeq(n, al);
    const a = base, b = mutate(base, rnd() * 0.15, al);
    let aa = a, bb = b;
    if (mode === 'overlap') { aa = randSeq(int(0, 60), al) + a + randSeq(int(0, 60), al); bb = b.slice(int(0, 30), b.length - int(0, 30)) || b; }
    add(aa, bb, { mode, molecule: prot ? 'protein' : 'DNA', exactCells: i % 7 === 6 ? 1e9 : 1000 });
  }
  for (let i = 0; i < 4; i++) { const base = randSeq(1800, 'ACGT'); add(base, mutate(base, 0.04), { mode: pick(['global', 'overlap']) }); }
  // too few anchors in the band: unrelated sequences, and band: false
  for (let i = 0; i < 4; i++) add(randSeq(200, 'ACGT'), randSeq(210, 'ACGT'), { exactCells: 100 });
  add(randSeq(150, 'ACGT'), randSeq(160, 'ACGT'), { exactCells: 100, band: false });
  add(randSeq(60, 'AC'), randSeq(61, 'AC'), { exactCells: 100 });
  // too large to align without a band
  add('A'.repeat(9000), 'C'.repeat(8000), {}); add('A'.repeat(9000), 'C'.repeat(8000), {}, 'pairwiseReference');
  write('tests/fixtures/parity-align-pairwise.json', pw);

  // ── several sequences ──
  const mu = [];
  const addM = (fn, args, extra) => mu.push(Object.assign({ fn, args }, extra || {}, run(() => A[fn](...args))));
  addM('multiple', [['ACGT']]); addM('multiple', [[]]); addM('progressive', [['ACGT']]); addM('progressive', [Array(41).fill('ACGT')]);
  addM('multiple', [['ACGT', 'ACGT']]); addM('progressive', [['ACGT', 'AGT', 'ACT']]); addM('multiple', [['ACGT', '']]); addM('progressive', [['ACGT', 'ACGT', '']]);
  for (let i = 0; i < 70; i++) {
    const prot = i % 3 === 2, al = prot ? PROT : 'ACGT', k = int(2, i % 10 === 0 ? 14 : 7), base = randSeq(int(5, 60), al);
    const seqs = Array.from({ length: k }, () => mutate(base, rnd() * 0.3, al) || 'A');
    const o = { molecule: prot ? 'protein' : 'DNA' };
    if (i % 4 === 1) o.mode = pick(['overlap', 'local', 'global']);
    if (i % 6 === 5) o.center = int(0, k - 1);
    if (i % 5 === 0) Object.assign(o, { gapOpen: pick([2, 5, 10]), gapExtend: pick([0.5, 1, 2]) });
    addM('multiple', [seqs, o]); addM('progressive', [seqs, o]);
  }
  // sequences long enough to force the star path in progressive
  { const base = randSeq(1600, 'ACGT'); addM('progressive', [[base, mutate(base, 0.01), mutate(base, 0.01)], {}]); }
  // profiles
  const alnOf = (k, prot) => { const al = prot ? PROT : 'ACGT', base = randSeq(int(4, 40), al); const m = A.multiple(Array.from({ length: Math.max(2, k) }, () => mutate(base, 0.25, al) || 'A'), { molecule: prot ? 'protein' : 'DNA' }); return m.rows; };
  addM('alignProfiles', [[], ['ACGT']]); addM('alignProfiles', [['ACGT'], []]); addM('alignProfiles', [['ACGT', 'AC'], ['ACGT']]); addM('alignProfiles', [['', ''], ['ACGT']]);
  addM('alignProfiles', [['ACGT'], ['AGT']]); addM('alignProfiles', [['A'.repeat(2100)], ['A'.repeat(2100)]]);
  for (let i = 0; i < 40; i++) { const prot = i % 3 === 2; addM('alignProfiles', [alnOf(int(1, 4), prot), alnOf(int(1, 4), prot), { molecule: prot ? 'protein' : 'DNA' }]); }
  addM('addToAlignment', [['AC-GT', 'ACAGT'], ['']]); addM('addToAlignment', [['AC-GT', 'ACAGT'], ['---']]); addM('addToAlignment', [['ACGT', 'ACGT'], []]);
  for (let i = 0; i < 25; i++) { const prot = i % 3 === 2, al = prot ? PROT : 'ACGT', rows = alnOf(int(1, 4), prot); addM('addToAlignment', [rows, Array.from({ length: int(1, 3) }, () => mutate(randSeq(int(3, 30), al), 0.2, al) || 'A'), { molecule: prot ? 'protein' : 'DNA' }]); }
  write('tests/fixtures/parity-align-multi.json', mu);

  // ── variants, consensus, reads against a reference ──
  const misc = [];
  const addX = (fn, args) => misc.push(Object.assign({ fn, args }, run(() => A[fn](...args))));
  addX('variants', ['', '']); addX('variants', ['ACGT', '----']); addX('variants', ['ACGT', 'ACGT']); addX('variants', ['A-CGT', 'ACC-T']); addX('variants', ['--ACGT', 'TTACGT']);
  addX('variants', ['AC--GT', 'ACTTGT']); addX('variants', ['ACGTAC', 'A--T-C']);
  for (let i = 0; i < 120; i++) {
    const ref = randSeq(int(5, 60), 'ACGT'), read = mutate(ref, rnd() * 0.4);
    const p = A.pairwise(ref, read || 'A', { mode: pick(['global', 'overlap']) });
    addX('variants', [p.a, p.b]);
    if (i % 4 === 0) { const L = int(1, 30); addX('variants', [randSeq(L, 'ACGT-'), randSeq(L, 'ACGT-')]); }
  }
  addX('consensus', [[]]); addX('consensus', [['']]); addX('consensus', [['A-C', 'A-C']]); addX('consensus', [['AC', 'AG', '--', 'TG']]); addX('consensus', [['A1', '1A', '12']]);
  for (let i = 0; i < 40; i++) { const k = int(1, 6), L = int(1, 25); addX('consensus', [Array.from({ length: k }, () => randSeq(L, 'ACGT--N9'))]); }
  const ref0 = randSeq(300, 'ACGT');
  addX('readAgainstReference', ['ACGT', '', {}]); addX('readAgainstReference', ['', 'ACGT', {}]);
  for (let i = 0; i < 40; i++) {
    const start = int(0, 200), read0 = mutate(ref0.slice(start, start + int(20, 90)), 0.1) || 'A';
    const rc = i % 2 ? require(path.join(core, 'dna.js')).reverseComplement(read0) : read0;
    const o = i % 5 === 0 ? { mode: pick(['global', 'local', 'overlap']) } : (i % 7 === 0 ? {} : undefined);
    addX('readAgainstReference', o === undefined ? [ref0, rc] : [ref0, rc, o]);
  }
  addX('readAgainstReference', ['MKVLAA', 'KVLA', { molecule: 'protein' }]); addX('readAgainstReference', ['MKVLAA', '', { molecule: 'protein' }]);
  addX('readAgainstReference', ['ACGTACGTAC', 'ACGTACGTAC', { exactCells: 1 }]);
  write('tests/fixtures/parity-align-misc.json', misc);

  // the other modules of the group, one script each (scripts/parity/align/<module>.js)
  const dir = path.join(__dirname, 'align');
  for (const m of ['tracks', 'logo', 'phylo', 'repstats', 'variant', 'contig', 'trace-qc', 'fastqreport', 'compare']) {
    const f = path.join(dir, m + '.js');
    if (fs.existsSync(f)) require(f)(Object.assign({}, ctx, { A, run, mutate, PROT }));
  }
};
