'use strict';
// logo.columns / conservation / logoScene over random and hand-made alignments, DNA and protein, with and without the correction.
const path = require('node:path');
module.exports = function ({ A, run, mutate, PROT, write, makeRng, core }) {
  const L = require(path.join(core, 'logo.js'));
  const { rnd, int, pick, randSeq } = makeRng(0x1090);
  const cases = [];
  const add = (fn, rows, opts) => cases.push(Object.assign({ fn, rows, opts }, run(() => L[fn](rows, opts))));
  for (const fn of ['columns', 'conservation', 'logoScene']) {
    add(fn, [], {}); add(fn, [''], {}); add(fn, ['ACGT', 'AC'], {}); add(fn, ['ACGT'], { from: 2, to: 2 }); add(fn, ['ACGT'], { from: -1 }); add(fn, ['ACGT'], { to: 9 });
    add(fn, ['ACGT'], {}); add(fn, ['----', '----'], {}); add(fn, ['ACGU', 'ACGT', 'acgt'], {}); add(fn, ['ACGU', 'ACGT'], { molecule: 'protein' });
    add(fn, ['AAAA', 'AAAA', 'AAAA'], { correction: false }); add(fn, ['ACGT', 'ACGT', 'ACGT', 'ACGT'], { correction: false });
    add(fn, ['AC-T', 'AC-T', 'A--T'], { from: 1, to: 3 });
  }
  for (let i = 0; i < 90; i++) {
    const prot = i % 3 === 2, al = (prot ? PROT : 'ACGT') + '-', k = int(1, 12), len = int(1, 40);
    const base = randSeq(len, prot ? PROT : 'ACGT');
    const rows = Array.from({ length: k }, () => { const m = base.split('').map(c => (rnd() < 0.25 ? pick(al.split('')) : c)); return m.join(''); });
    const opts = { molecule: prot ? 'protein' : 'DNA' };
    if (i % 4 === 0) opts.correction = false;
    if (i % 5 === 0) { opts.from = int(0, len - 1); opts.to = int(opts.from + 1, len); }
    if (i % 7 === 0) Object.assign(opts, { cw: int(8, 30), bitHeight: int(20, 60), margin: int(10, 40), title: 'T' + i });
    add('columns', rows, opts); add('conservation', rows, opts);
    if (i % 2 === 0) add('logoScene', rows, opts);
  }
  // an alignment that the aligner made
  { const base = randSeq(60, 'ACGT'); const m = A.multiple(Array.from({ length: 6 }, () => mutate(base, 0.15)), {}); add('logoScene', m.rows, {}); add('columns', m.rows, {}); }
  write('tests/fixtures/parity-align-logo.json', cases);
};
