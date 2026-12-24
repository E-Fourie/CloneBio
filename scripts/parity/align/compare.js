'use strict';
// compare: two documents (sequence edits, features, primers, document fields), the gapped rows, and the wrapped blocks.
const path = require('node:path');
module.exports = function ({ run, write, makeRng, core }) {
  const C = require(path.join(core, 'compare.js'));
  const { rnd, int, pick, randSeq } = makeRng(0xc0ffee);
  const cases = [], blk = [];

  const feat = (type, name, from, to, strand, quals) => {
    const f = { type, locations: [{ from, to, strand }], strand };
    if (name !== null) f.name = name;
    if (quals) f.qualifiers = quals;
    return f;
  };
  const randFeat = n => {
    const from = int(0, n - 12), to = Math.min(n, from + int(3, 40)), strand = pick([1, -1, 0]);
    const q = {};
    if (rnd() < 0.5) q.label = ['L' + int(1, 5)];
    if (rnd() < 0.4) q.note = ['n' + int(1, 3)];
    if (rnd() < 0.2) q.translation = ['M' + randSeq(5, 'ACDEF')];
    if (rnd() < 0.2) q.gene = ['g'];
    const f = feat(pick(['CDS', 'gene', 'promoter', 'misc_feature']), rnd() < 0.8 ? pick(['alpha', 'beta', 'gamma', 'delta', 'tag']) : null, from, to, strand, Object.keys(q).length ? q : undefined);
    if (rnd() < 0.1) f.locations.push({ from: Math.min(n - 2, to + 3), to: Math.min(n, to + 9), strand });
    return f;
  };
  const edit = (s, kind, at, len) => kind === 'sub' ? s.slice(0, at) + randSeq(len, 'ACGT') + s.slice(at + len) : kind === 'del' ? s.slice(0, at) + s.slice(at + len) : s.slice(0, at) + randSeq(len, 'ACGT') + s.slice(at);
  const compare = (a, b, maxText) => cases.push(Object.assign({ a, b, maxText }, run(() => C.compare(a, b, maxText === undefined ? undefined : { maxText }))));

  // simple, hand-made
  const d = (seq, extra) => Object.assign({ name: 'x', circular: true, molecule: 'DNA', seq, features: [], primers: [] }, extra);
  compare(d(''), d('')); compare(d('ACGT'), d('ACGT')); compare(d('ACGT'), d('')); compare(d(''), d('ACGT')); compare(d('ACGTACGTAC'), d('ACGTTCGTAC'));
  compare(d('A'.repeat(60)), d('A'.repeat(30) + 'C' + 'A'.repeat(30))); compare(d('ACGT'), d('TGCA')); compare(d('héllo wörld, héllo'), d('hello world, héllo'));
  compare(d('ACGTACGTACGTAAAACCCCGGGGTTTT'), d('ACGTACGTACGTCCCCGGGGTTTT')); compare(d('ACGTACGTACGTCCCCGGGGTTTT'), d('ACGTACGTACGTAAAACCCCGGGGTTTT'));
  compare({ seq: 'ACGT' }, { seq: 'ACGT', name: 'n' }); compare({ seq: 'ACGT', name: 'a' }, { seq: 'ACGT', name: 'b', circular: false, molecule: 'RNA' });
  compare({ seq: 'MKV', molecule: 'protein' }, { seq: 'MKVL', molecule: 'protein' }); compare({}, {}); compare({ seq: 'AC', features: [feat('gene', 'g', 0, 2, 1)] }, { seq: 'AC', features: [] });
  compare({ seq: 'ACGT' }, { seq: 'ACGT', circular: 0 }); compare({ seq: 'ACGT', circular: null }, { seq: 'ACGT', circular: true });

  // random pairs: edits, features carried along or not, primers
  for (let i = 0; i < 60; i++) {
    const n = int(60, 260), seq = randSeq(n, i % 11 === 10 ? 'ACDEFGHIKL' : 'ACGT');
    const feats = Array.from({ length: int(0, 5) }, () => randFeat(n));
    const primers = Array.from({ length: int(0, 3) }, (_, k) => ({ name: 'p' + k, seq: randSeq(18, 'ACGT') }));
    const a = { name: 'doc', circular: i % 2 === 0, molecule: i % 11 === 10 ? 'protein' : 'DNA', seq, features: feats, primers };
    let s2 = seq;
    const edits = [];
    for (let k = int(0, 5); k > 0; k--) { const kind = pick(['sub', 'del', 'ins']), len = int(1, i % 7 === 0 ? 70 : 5), at = int(0, s2.length - len - 1); if (at < 0) continue; s2 = edit(s2, kind, at, len); edits.push(kind); }
    const b = JSON.parse(JSON.stringify(a)); b.seq = s2;
    // features: some keep their numbers (not carried), some are moved by the length change, some change
    b.features = b.features.map(f => { const g = JSON.parse(JSON.stringify(f)); const r = rnd(); const dl = s2.length - n;
      if (r < 0.3) for (const l of g.locations) { l.from = Math.max(0, Math.min(s2.length - 1, l.from + dl)); l.to = Math.max(l.from + 1, Math.min(s2.length, l.to + dl)); }
      else if (r < 0.4) g.name = 'renamed'; else if (r < 0.5) g.strand = -g.strand || 1; else if (r < 0.6) { g.qualifiers = Object.assign({}, g.qualifiers, { note: ['changed'], z: ['1'] }); }
      else if (r < 0.65) g.type = 'rep_origin'; else if (r < 0.7) g.locations[0].to = Math.min(s2.length, g.locations[0].to + 5);
      return g; });
    if (rnd() < 0.3) b.features.pop(); if (rnd() < 0.3) b.features.push(randFeat(s2.length));
    if (rnd() < 0.4) b.primers = b.primers.map((p, k) => (k === 0 ? Object.assign({}, p, { seq: randSeq(18, 'ACGT') }) : p)).concat(rnd() < 0.5 ? [{ name: 'new', seq: 'ACGTACGTAC' }] : []);
    if (rnd() < 0.2) b.name = 'doc2'; if (rnd() < 0.2) b.circular = !b.circular; if (rnd() < 0.1) b.molecule = 'RNA';
    compare(a, b, i % 5 === 0 ? pick([3, 10, 200]) : undefined);
  }
  // identical documents with their features shifted by an insertion at the start
  for (let i = 0; i < 6; i++) {
    const n = 120, seq = randSeq(n, 'ACGT'), ins = randSeq(int(1, 12), 'ACGT'), feats = Array.from({ length: 3 }, () => randFeat(n));
    const a = d(seq, { features: feats }), b = d(ins + seq, { features: feats.map(f => Object.assign({}, f, { locations: f.locations.map(l => Object.assign({}, l, { from: l.from + ins.length, to: l.to + ins.length })) })) });
    compare(a, b);
  }
  // so different that the search gives up (one block), and more than 500 changes
  compare(d(randSeq(200, 'ACGT')), d(randSeq(200, 'ACGT')));
  { const s = randSeq(3000, 'ACGT'); let t = ''; for (let i = 0; i < s.length; i++) t += i % 5 === 2 ? 'ACGT'[(('ACGT'.indexOf(s[i]) + 1) % 4)] : s[i]; compare(d(s), d(t)); }
  write('tests/fixtures/parity-align-compare.json', cases);

  // wrapped blocks, from the rows of the comparisons above
  for (const c of cases) {
    if (!c.out || c.out.rows.a.length < 30 || c.out.rows.a.length > 400 || blk.length > 40) continue;
    const rows = c.out.rows;
    for (const w of [undefined, 10, 25.7, 0, -5, 7, 100]) blk.push(Object.assign({ rows: { a: rows.a, marks: rows.marks, b: rows.b }, width: w }, run(() => C.blocks(rows, w))));
  }
  write('tests/fixtures/parity-align-compare-blocks.json', blk);
};
