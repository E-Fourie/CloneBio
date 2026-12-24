'use strict';
// tracks.fromRows over alignments of reads to references (real aligner output, plus hand-made rows).
const path = require('node:path');
module.exports = function ({ A, run, mutate, write, makeRng, core }) {
  const T = require(path.join(core, 'tracks.js'));
  const { rnd, int, pick, randSeq } = makeRng(0x7acc5);
  const cases = [];
  const add = (a, b) => cases.push(Object.assign({ ref: a, read: b }, run(() => T.fromRows(a, b))));
  add('', ''); add('ACGT', 'ACGT'); add('ACGT', '----'); add('ACGT', '--GT'); add('ACGT', 'AC--'); add('AC-GT', 'ACTGT'); add('ACGT', 'A-GT');
  add('A--CGT', 'ATTC-T'); add('--ACGT--', 'TTACGTTT'); add('ACGT', 'AC'); add('AC', 'ACGT'); add('ACGT', 'TGCA'); add('-A-', 'TAT'); add('---', 'ACG');
  for (let i = 0; i < 160; i++) {
    const ref = randSeq(int(5, 80), 'ACGT'), read = mutate(ref.slice(int(0, 10), ref.length - int(0, 10)), rnd() * 0.3) || 'A';
    const r = A.readAgainstReference(ref, read, { mode: pick(['overlap', 'global']) });
    add(r.a, r.b);
    if (i % 5 === 0) { const L = int(1, 30); add(randSeq(L, 'ACGT-'), randSeq(L, 'ACGT-')); }
  }
  write('tests/fixtures/parity-align-tracks.json', cases);
};
