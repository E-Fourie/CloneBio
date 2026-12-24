'use strict';
// contig: the column rule, assembly, verification (with its text report), and the primer-walk plan.
const path = require('node:path');
module.exports = function ({ run, mutate, write, makeRng, core }) {
  const C = require(path.join(core, 'contig.js'));
  const dna = require(path.join(core, 'dna.js'));
  const { rnd, int, pick, randSeq } = makeRng(0xc0171);
  const qual = (n, lo, hi) => Array.from({ length: n }, (_, i) => (i < 3 || i > n - 4 ? int(3, 15) : int(lo, hi)));
  const mkRead = (name, bases, lo = 25, hi = 45) => ({ name, bases, quality: qual(bases.length, lo, hi) });

  // ── the column rule ──
  const col = [];
  const cc = calls => col.push(Object.assign({ calls }, run(() => C.consensusCall(calls))));
  cc([]); cc([{ base: 'N', q: 30 }]); cc([{ base: 'A', q: -1 }]); cc([{ base: 'A', q: 20 }, { base: 'A', q: 20 }]); cc([{ base: 'A', q: 30 }, { base: 'G', q: 10 }]);
  cc([{ base: 'G', q: 30 }, { base: 'C', q: 30 }]); cc(Array.from({ length: 10 }, () => ({ base: 'T', q: 40 }))); cc([{ base: '-', q: 20 }, { base: 'A', q: 20 }]);
  cc([{ base: 'A', q: 0 }, { base: 'C', q: 0 }]); cc([{ base: 'A', q: 100 }, { base: 'C', q: 100 }]); cc([{ base: 'A', q: 1e-9 }]); cc([{ base: '-', q: 5 }]);
  for (let i = 0; i < 150; i++) {
    const k = int(1, 6);
    cc(Array.from({ length: k }, () => ({ base: pick(['A', 'C', 'G', 'T', 'A', 'C', 'G', 'T', '-', 'N']), q: pick([0, 3, 10, 15, 20, 30, 40, 60, int(0, 60), int(0, 60) + rnd()]) })));
  }
  write('tests/fixtures/parity-align-contig-column.json', col);

  // ── assembly ──
  const asm = [];
  const as = (reads, opts) => asm.push(Object.assign({ reads, opts }, run(() => C.assemble(reads, opts))));
  as([], undefined); as([{ name: 'e', bases: '', quality: [] }], undefined); as([{ bases: 'ACGT', quality: [] }], undefined); as([{ name: 'x', bases: 'acgtnnZZ', quality: [10, 20] }], undefined);
  for (let i = 0; i < 26; i++) {
    const g = randSeq(int(120, 260), 'ACGT'), k = int(2, 5), reads = [];
    for (let j = 0; j < k; j++) {
      const from = int(0, g.length - 50), len = int(45, 110);
      let b = g.slice(from, from + len);
      if (rnd() < 0.6) b = mutate(b, rnd() * 0.06) || 'A';
      if (rnd() < 0.5) b = dna.reverseComplement(b);
      const r = mkRead(rnd() < 0.85 ? 'r' + (j + 1) : '', b, int(8, 30), int(30, 50));
      if (rnd() < 0.1) r.quality.length = int(0, r.quality.length);
      if (rnd() < 0.05) r.bases = r.bases.toLowerCase();
      reads.push(r);
    }
    if (i % 6 === 0) reads.push(mkRead('stranger', randSeq(60, 'ACGT')));
    const opts = i % 3 === 0 ? { minOverlap: pick([10, 15, 30]), minIdentity: pick([0.7, 0.9]), flagQ: pick([10, 25]), highQ: pick([20, 40]), weakQ: pick([15, 30]) } : undefined;
    as(reads, opts);
  }
  write('tests/fixtures/parity-align-contig-assemble.json', asm);

  // ── verification, with the text report ──
  const ver = [];
  const vf = (reference, reads, opts) => ver.push(Object.assign({ reference, reads, opts }, run(() => { const r = C.verify(reference, reads, opts); return { report: r, text: C.reportText(r) }; })));
  const ref0 = randSeq(150, 'ACGT');
  vf(ref0, [], undefined); vf(ref0, [mkRead('short', 'ACGT')], undefined); vf(ref0, [mkRead('junk', randSeq(60, 'ACGT'))], undefined);
  vf(ref0, [mkRead('whole', ref0)], { minAligned: 20 });
  for (let i = 0; i < 22; i++) {
    const n = int(100, 180), ref = randSeq(n, 'ACGT'), circular = i % 3 !== 0, reads = [];
    const k = int(1, 4);
    for (let j = 0; j < k; j++) {
      const len = int(40, 90), from = int(0, n - 1);
      let b = circular ? (ref + ref).slice(from, from + len) : ref.slice(Math.min(from, n - len), Math.min(from, n - len) + len);
      if (i % 4 === 1 && j === 0) { const at = int(10, b.length - 10); b = b.slice(0, at) + ({ A: 'C', C: 'G', G: 'T', T: 'A' }[b[at]]) + b.slice(at + 1); }       // a substitution
      else if (i % 4 === 2 && j === 0) { const at = int(10, b.length - 12); b = b.slice(0, at) + b.slice(at + 1); }                                                // a deletion
      else if (i % 4 === 3 && j === 0) { const at = int(10, b.length - 10); b = b.slice(0, at) + pick(['A', 'C', 'G', 'T']) + b.slice(at); }                       // an insertion
      else if (rnd() < 0.3) b = mutate(b, 0.04) || 'A';
      if (rnd() < 0.5) b = dna.reverseComplement(b);
      const r = mkRead(j % 2 ? 'rev' + j : 'fwd' + j, b, int(5, 25), int(25, 50));
      if (i % 5 === 0 && j === 0) r.quality = r.quality.map(() => int(2, 18));
      reads.push(r);
    }
    const opts = { circular, minAligned: pick([20, 30]), minIdentity: pick([0.7, 0.8]) };
    if (i % 2 === 0) Object.assign(opts, { minQ: pick([10, 20, 30]), minDepth: pick([1, 2]), bothStrands: i % 4 === 0 });
    if (i % 5 === 1) opts.required = [{ from: int(0, n >> 1), to: int(n >> 1, n), label: 'insert' }];
    if (i % 7 === 3 && circular) opts.required = [{ from: n - 20, to: 20 }];
    vf(ref, reads, opts);
  }
  // reads that tile the whole reference: a MATCH, then the same with a confirmed and with a conflicting substitution
  for (let i = 0; i < 8; i++) {
    const n = int(100, 140), ref = randSeq(n, 'ACGT'), circular = i % 2 === 0, reads = [], step = 35, len = 70;
    for (let s = 0, j = 0; s < (circular ? n : n - len + step); s += step, j++) {
      let from = circular ? s : Math.min(s, n - len), b = (ref + ref).slice(from, from + len);
      if (i >= 2 && j === 1) { const at = 30; b = b.slice(0, at) + ({ A: 'C', C: 'G', G: 'T', T: 'A' }[b[at]]) + b.slice(at + 1); }
      if (i >= 4 && j === 2 && i < 6) { const at = 10; b = b.slice(0, at) + ({ A: 'C', C: 'G', G: 'T', T: 'A' }[b[at]]) + b.slice(at + 1); }
      reads.push(mkRead(j % 2 ? 'rev' + j : 'fwd' + j, j % 2 ? dna.reverseComplement(b) : b, 30, 50));
    }
    vf(ref, reads, { circular, minAligned: 30, minQ: i >= 6 ? 45 : 20, bothStrands: i === 7 });
  }
  vf('acgtrynX-1' + randSeq(100, 'ACGT'), [], undefined);
  write('tests/fixtures/parity-align-contig-verify.json', ver);

  // ── primer walking: the plan is made from a verify report, which the Rust recomputes ──
  const plan = [];
  const pg = (reference, reads, vopts, popts) => plan.push(Object.assign({ reference, reads, vopts, popts }, run(() => C.planGaps(reference, C.verify(reference, reads, vopts), popts))));
  for (let i = 0; i < 12; i++) {
    const n = i < 5 ? 1500 : int(300, 500), ref = randSeq(n, 'ACGT'), circular = i % 2 === 0, len = i < 5 ? 80 : 70;
    const reads = [mkRead('a', ref.slice(0, len)), mkRead('b', dna.reverseComplement(ref.slice(n >> 1, (n >> 1) + len)))];
    if (i % 3 === 0) reads.push(mkRead('c', ref.slice(n - len)));
    const popts = i < 5 ? (i === 0 ? undefined : { maxSteps: pick([1, 3, 8]), window: pick([0, 5, 12]) }) : { skip: 10, readLen: 90, margin: 5, window: pick([6, 12]), maxSteps: 12, primerLen: pick([18, 20, 24]) };
    pg(ref, reads, { circular, minAligned: 30 }, popts);
  }
  { const ref = 'ACGT'.repeat(100); pg(ref, [mkRead('a', ref.slice(0, 80))], { circular: false, minAligned: 30 }, { maxSteps: 2 }); }
  { const ref = randSeq(300, 'ACGT'); pg(ref, [mkRead('a', ref.slice(0, 60))], { circular: false, minAligned: 30 }, { skip: 10, readLen: 90, margin: 5, tmMin: 40, tmMax: 45, gcMin: 30, gcMax: 35 }); }
  { const ref = randSeq(200, 'ACGT') + 'NNNNNNNNNNNNNNNNNNNNNNNN' + randSeq(200, 'ACGT'); pg(ref, [mkRead('a', ref.slice(0, 60))], { circular: true, minAligned: 30 }, { skip: 10, readLen: 90, margin: 5 }); }
  { const ref = randSeq(300, 'ACGT'); pg(ref, [mkRead('a', ref.slice(0, 60))], { circular: false, minAligned: 30 }, { skip: 10, readLen: 90, margin: 5, primerLen: 130, window: 2 }); pg(ref, [mkRead('a', ref.slice(0, 60))], { circular: false, minAligned: 30 }, { skip: 10, readLen: 90, margin: 5, primerLen: 6, window: 2 }); }
  write('tests/fixtures/parity-align-contig-plan.json', plan);
};
