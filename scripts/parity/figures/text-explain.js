'use strict';
// explain: real digest and restriction-clone results on seeded sequences, then the error paths.
module.exports = function ({ write, makeRng, load }) {
  const E = load('explain'), digest = load('digest'), C = load('cloning'), fmt = load('formats');
  const { rnd, int, pick } = makeRng(0xf16a10);
  const filler = n => Array.from({ length: n }, () => 'ACGT'[int(0, 3)]).join('');
  const j = x => JSON.parse(JSON.stringify(x));
  const out = { digests: [], constructs: [], errors: [], resolve: [] };
  const sites = ['GAATTC', 'GGATCC', 'AAGCTT', 'GCGGCCGC', 'GATATC', 'CTGCAG', 'GGTACC', 'TCTAGA', 'CCCGGG'];
  const names = ['EcoRI', 'BamHI', 'HindIII', 'NotI', 'EcoRV', 'PstI', 'KpnI', 'XbaI', 'SmaI', 'NoSuchEnzyme'];
  for (let i = 0; i < 14; i++) {
    let seq = filler(int(10, 30));
    for (let k = int(0, 4); k > 0; k--) seq += pick(sites) + filler(int(5, 40));
    const doc = fmt.makeDoc({ name: pick(['ring', 'lin', 'p', 'x1']) + i, seq, circular: rnd() < 0.5, features: [] });
    const en = Array.from({ length: int(1, 4) }, () => pick(names));
    let result; try { result = digest.digest(doc, en); } catch (e) { out.errors.push({ kind: 'digest', message: e.message }); continue; }
    const ctx = j({ doc, result }); let ex, err = null;
    try { ex = E.explainDigest(ctx); } catch (e) { err = e.message; }
    out.digests.push({ ctx, ex: ex || null, err });
  }
  const s1 = { EcoRI: 'GAATTC', BamHI: 'GGATCC', HindIII: 'AAGCTT', PstI: 'CTGCAG' }, four = Object.keys(s1);
  for (let i = 0; i < 12; i++) {
    const e1 = pick(four), e2 = pick(four);
    const vec = fmt.makeDoc({ name: 'vec', seq: filler(80) + s1[e1] + filler(int(10, 30)) + s1[e2] + filler(80), circular: true, features: [] });
    const ins = fmt.makeDoc({ name: 'ins', seq: filler(30) + s1[e1] + filler(int(20, 50)) + s1[e2] + (rnd() < 0.3 ? filler(20) + s1[e1] : '') + filler(30), circular: false, features: [] });
    const spec = { vector: { doc: vec, enzymes: e1 === e2 ? [e1] : [e1, e2] }, insert: { doc: ins, enzymes: e1 === e2 ? [e1] : [e1, e2] } };
    if (rnd() < 0.3) spec.insert.enzymes = [pick(four)];
    let result; try { result = C.restrictionClone(spec); } catch (e) { out.errors.push({ kind: 'clone', message: e.message }); continue; }
    const ctx = j({ spec, result }); let ex, err = null;
    try { ex = E.explainConstruct(ctx); } catch (e) { err = e.message; }
    out.constructs.push({ ctx, ex: ex || null, err });
  }
  const bad = [
    { doc: { name: 'x', seq: '' }, result: { circular: true, perEnzyme: [{ name: 'EcoRI', sites: 'many' }], unknown: [], cuts: [], fragments: [{ length: 1 }], notes: [] } },
    { doc: { name: 'x', seq: 'ACGT' }, result: { circular: false, perEnzyme: [], unknown: [], cuts: [], fragments: [{ length: 4 }], notes: [] } },
    { doc: { name: 'x', seq: 'ACGT' }, result: { circular: false, perEnzyme: [{ name: 'E', sites: 1.5 }], unknown: [], cuts: [], fragments: [{ length: 4 }], notes: [] } },
    { doc: { name: 'x', seq: 'ACGT' }, result: null }, {}, { doc: null }
  ];
  for (const ctx of bad) { let ex = null, err = null; try { ex = E.explainDigest(ctx); } catch (e) { err = e.message; } if (err && /^Cannot read/.test(err)) continue; out.errors.push({ kind: 'digestBad', ctx, ex, err }); }
  for (const ctx of [{}, { spec: {}, result: {} }, { spec: { vector: { doc: { name: 'v' } } }, result: { products: [] } }]) { let ex = null, err = null; try { ex = E.explainConstruct(ctx); } catch (e) { err = e.message; } if (err && /^Cannot read/.test(err)) continue; out.errors.push({ kind: 'constructBad', ctx, ex, err }); }
  for (const [c, p] of [[{ a: { b: [{ c: 7 }] } }, 'a.b[0].c'], [{ a: 1 }, 'x.y'], [{ a: [1, 2] }, 'a[1]'], [{ a: [1] }, 'a[5]'], [{ a: null }, 'a.b'], [{ a: 'str' }, 'a.length'], [{ a: { b: 2 } }, 'a'], [{}, '']]) {
    const r = E.resolve(c, p); out.resolve.push({ c, p, out: r === undefined ? null : r, undef: r === undefined });
  }
  out.rules = E.RULES;
  write('tests/fixtures/parity-figures-explain.json', out);
};
