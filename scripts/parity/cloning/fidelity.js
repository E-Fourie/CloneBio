// fidelity.js (Golden Gate overhang fidelity): sets, design and junction choice, with the measured tables and a custom one.
'use strict';

module.exports = ({ write, makeRng, req, run }) => {
  const { rnd, int, pick, randSeq } = makeRng(0xF1DE11);
  const fid = req('fidelity');
  const dna = req('dna');
  const rc = dna.reverseComplement;

  const out = { constants: { limits: fid.LIMITS, all: fid.ALL, basisText: fid.BASIS_TEXT } };
  const sparse = { meta: { verified: true, enzyme: 'TestI', condition: 'a test', source: { citation: 'made up for the test' } }, model: { wc: 1, wobble: 0.15, mismatch: 0.01 }, counts: { AAAA: { TTTT: 50, AAAA: 3, CCCC: 1 }, CCCC: { GGGG: 40, TTTT: 7 }, ACGT: { ACGT: 5 }, GGGG: { CCCC: 20, AAAA: 2 } } };
  const tables = {
    sparse,
    placeholder: { meta: { verified: false }, model: { wc: 1, wobble: 0.15, mismatch: 0.01 } },
    noCounts: { meta: { verified: true, enzyme: 'NoCountsI' }, model: { wc: 1, wobble: 0.5, mismatch: 0.1 } },
    bare: { meta: { verified: true, enzyme: '', source: {} }, model: { wc: 2, wobble: 0.3, mismatch: 0.05 }, counts: {} },
    emptyMeta: { model: { wc: 1, wobble: 0.15, mismatch: 0.01 } }
  };
  out.tables = tables;
  const pushTable = id => tables[id];

  // the table choices tried: [label, opts]
  const enzymes = [undefined, 'BsaI', 'BsmBI', 'Esp3I', 'BbsI', 'BpiI', 'SapI', 'Eco31I', 'BsaI-HFv2', 'BsmBI-v2', 'bsai', 'Bsa-I', 'BsmBI-v2x', 'nonsense', '', 'Esp3I-like', 'BbsI-HF'];
  out.forEnzyme = enzymes.map(n => ({ name: n === undefined ? null : n, enzyme: (n && fid.DATA.forEnzyme(n) ? fid.DATA.forEnzyme(n).meta.enzyme : null) }));
  const optsFor = i => {
    const k = i % 5;
    if (k === 0) return {};
    if (k === 1) return { enzyme: pick(enzymes) };
    if (k === 2) return { data: tables[pick(Object.keys(tables))] };
    if (k === 3) return { enzyme: pick(enzymes), data: rnd() < 0.3 ? tables[pick(Object.keys(tables))] : undefined };
    return { enzyme: pick(['BsaI', 'BsmBI', 'SapI']) };
  };
  const dropUndef = o => JSON.parse(JSON.stringify(o));

  // affinity: measured tables, and the model for the others
  out.affinity = [];
  const tnames = Object.keys(tables);
  for (let i = 0; i < 80; i++) {
    const x = pick(fid.ALL), y = rnd() < 0.5 ? rc(x) : pick(fid.ALL), t = i % 3 === 0 ? null : i % 3 === 1 ? pick(tnames) : 'bsmbi';
    const d = t === null ? undefined : t === 'bsmbi' ? fid.DATA.forEnzyme('BsmBI') : tables[t];
    out.affinity.push({ x, y, table: t, expected: fid.affinity(x, y, d) });
  }
  out.basisTexts = Object.keys(tables).map(t => ({ table: t, basis: fid.basisOf(tables[t]), text: fid.basisTextOf(tables[t]) }));
  out.risk = [0, 0.5, 0.79999, 0.8, 0.85, 0.8999, 0.9, 0.95, 1, 1.2, -1].map(f => ({ f, expected: fid.risk(f) }));
  out.usable = ['AAAA', 'AATT', 'ACGT', 'acgt', 'AAA', 'AAAAA', 'ACGN', '', 'CCGG', 'GCGC', 'TTAA'].map(x => ({ x, expected: fid.usable(x) }));

  // a set of overhangs from the pool, with the mistakes people make mixed in
  const palin = ['AATT', 'GATC', 'CCGG', 'TTAA', 'GCGC'];
  const randomSet = () => {
    const n = int(0, 9), set = [];
    for (let k = 0; k < n; k++) {
      const r = rnd();
      let x = r < 0.7 ? pick(fid.ALL) : r < 0.78 ? pick(palin) : r < 0.84 && set.length ? pick(set) : r < 0.9 && set.length ? rc(pick(set)) : r < 0.93 ? randSeq(int(0, 6), 'ACGTN') : r < 0.96 ? pick(fid.ALL).toLowerCase() : pick(fid.ALL);
      set.push(x);
    }
    return set;
  };
  out.check = []; out.setFidelity = [];
  for (let i = 0; i < 100; i++) {
    const set = randomSet();
    out.check.push({ set, expected: fid.check(set) });
    const o = optsFor(i);
    out.setFidelity.push({ set, opts: dropUndef(o), expected: fid.setFidelity(set, o) });
  }
  // the classic good BsaI set, and an overhang set with no problems and a lot of cross-talk
  for (const set of [['AATG', 'GCTT', 'TCCT', 'ACTA'], ['AAAA', 'AAAC'], ['ACGT'], [], ['AAAA'], ['AAAC', 'GTTT']]) for (const e of [undefined, 'BsaI', 'BsmBI', 'SapI'])
    out.setFidelity.push({ set, opts: e ? { enzyme: e } : {}, expected: fid.setFidelity(set, e ? { enzyme: e } : {}) });

  out.designSet = [];
  for (let i = 0; i < 26; i++) {
    const n = int(0, 8), o = optsFor(i);
    if (rnd() < 0.5) o.fixed = Array.from({ length: int(0, 3) }, () => pick(fid.ALL.filter(fid.usable)));
    if (rnd() < 0.5) o.exclude = Array.from({ length: int(0, 12) }, () => pick(fid.ALL));
    if (rnd() < 0.3) o.passes = pick([0, 1, 5]);
    out.designSet.push({ n, opts: dropUndef(o), expected: fid.designSet(n, o) });
  }
  out.designSet.push({ n: 2, opts: { fixed: ['AATG', 'GCTT', 'TCCT'] }, expected: fid.designSet(2, { fixed: ['AATG', 'GCTT', 'TCCT'] }) });
  out.designSet.push({ n: 3, opts: { fixed: ['AATT', 'AAA'] }, expected: fid.designSet(3, { fixed: ['AATT', 'AAA'] }) });
  out.designSet.push({ n: 12, opts: { enzyme: 'BsaI' }, expected: fid.designSet(12, { enzyme: 'BsaI' }) });

  out.designJunctions = [];
  for (let i = 0; i < 30; i++) {
    const len = int(0, 400), seq = rnd() < 0.2 ? randSeq(len, 'ACGTN').toLowerCase() : randSeq(len);
    const np = int(0, 6), positions = [];
    let at = int(-5, 40);
    for (let k = 0; k < np; k++) { positions.push(at); at += int(0, 80); }
    const o = optsFor(i);
    if (rnd() < 0.5) o.window = pick([0, 2, 8, 20]);
    if (rnd() < 0.4) o.fixed = Array.from({ length: int(0, 2) }, () => pick(fid.ALL.filter(fid.usable)));
    if (rnd() < 0.3) o.beam = pick([1, 3, 24]);
    out.designJunctions.push({ seq, positions, opts: dropUndef(o), expected: run(() => fid.designJunctions(seq, positions, o)) });
  }
  write('tests/fixtures/parity-cloning-fidelity.json', out);
};
