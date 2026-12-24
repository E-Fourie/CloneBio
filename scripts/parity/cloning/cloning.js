// cloning.js: the cloning methods built on assembly: restriction cloning (one insert and several), Golden Gate, overlap assembly and its
// primers, TA / blunt insertion, the insert-making helpers and the ligation calculator.
// Documents appear in specs and results as their index in the case's `docs` list. designOverlapPrimers leans on pcr.js and thermo.js
// (another group's modules): the calls it makes are recorded and replayed through a PrimerTools backend in the Rust test.
'use strict';

module.exports = ({ write, makeRng, req, run }) => {
  const { rnd, int, pick, randSeq } = makeRng(0xC10A12);
  const C = req('cloning');
  const A = req('assembly');
  const enz = req('enzymes');
  const dna = req('dna');
  const pcr = req('pcr');
  const thermo = req('thermo');
  const rc = dna.reverseComplement;
  const out = {};

  const canon = v => JSON.stringify(v, (k, x) => (x && typeof x === 'object' && !Array.isArray(x) ? Object.fromEntries(Object.keys(x).sort().map(q => [q, x[q]])) : x));
  // a result with every document replaced by its index in `docs`
  const norm = (v, docs) => {
    if (Array.isArray(v)) return v.map(x => norm(x, docs));
    if (v && typeof v === 'object') {
      const o = {};
      for (const [k, x] of Object.entries(v)) o[k] = k === 'doc' && docs.includes(x) ? docs.indexOf(x) : norm(x, docs);
      return o;
    }
    return v;
  };
  const clone = o => JSON.parse(JSON.stringify(o));

  const SITE = { EcoRI: 'GAATTC', BamHI: 'GGATCC', PstI: 'CTGCAG', KpnI: 'GGTACC', SmaI: 'CCCGGG', HindIII: 'AAGCTT', XbaI: 'TCTAGA', SacI: 'GAGCTC', NotI: 'GCGGCCGC', EcoRV: 'GATATC', BglII: 'AGATCT', SalI: 'GTCGAC', XhoI: 'CTCGAG', NcoI: 'CCATGG', NdeI: 'CATATG', BsaI: 'GGTCTC', BsmBI: 'CGTCTC', SapI: 'GCTCTTC', BbsI: 'GAAGAC' };
  const plant = (n, names, circular) => {
    let s = randSeq(n);
    for (const nm of names) { const at = int(0, s.length); s = s.slice(0, at) + (rnd() < 0.7 ? SITE[nm] : rc(SITE[nm])) + randSeq(int(0, 8)) + s.slice(at); }
    return s;
  };
  const feat = (n, id, circular) => {
    const from = int(0, n - 2), to = int(from + 1, n);
    return { id, type: 'CDS', name: 'f' + id, strand: pick([1, -1]), locations: [{ from, to, strand: pick([1, -1]) }], locOp: 'join', qualifiers: { gene: ['g' + id] }, qOrder: ['gene'] };
  };
  const mkDoc = (name, seq, circular, nf) => ({ name, seq, circular, features: Array.from({ length: nf }, (_, i) => feat(seq.length, i + 1, circular)) });
  const bind = (spec, docs) => { const s = clone(spec); const fix = x => { if (x && typeof x.doc === 'number') x.doc = docs[x.doc]; }; fix(s.vector); fix(s.insert); (s.inserts || []).forEach(fix); (s.parts || []).forEach(fix); return s; };

  // ── restriction cloning ──
  const PAIRS = [['EcoRI', 'BamHI'], ['EcoRI', 'EcoRI'], ['PstI', 'KpnI'], ['HindIII', 'XbaI'], ['SmaI', 'EcoRV'], ['SalI', 'XhoI'], ['NcoI', 'NdeI'], ['SacI', 'PstI'], ['BamHI', 'BglII'], ['EcoRI', 'XhoI'], ['NotI', 'NotI']];
  out.clone = [];
  const cloneCase = (docs, spec) => {
    const r = run(() => C.restrictionClone(bind(spec, docs)));
    out.clone.push({ docs, spec, expected: r.threw ? r : norm(r, docs) });
  };
  for (let i = 0; i < 9; i++) {
    const [e1, e2] = pick(PAIRS), vec = mkDoc('vec', plant(int(30, 80), [e1, e2]), true, int(0, 3)), ins = mkDoc('ins', plant(int(20, 60), [e1, e2]), rnd() < 0.2, int(0, 3));
    const spec = { vector: { doc: 0, enzymes: [e1, e2] }, insert: { doc: 1, enzymes: rnd() < 0.8 ? [e1, e2] : [e1, pick(PAIRS)[1]] } };
    if (rnd() < 0.25) spec.vector.pick = int(0, 1);
    if (rnd() < 0.25) spec.insert.pick = int(0, 2);
    if (rnd() < 0.1) spec.vector.enzymes.push('Nope');
    cloneCase([vec, ins], spec);
  }
  // one insert given in a list, a vector or insert nothing cuts, an enzyme the list lacks
  { const [e1, e2] = ['EcoRI', 'BamHI'], vec = mkDoc('vec', plant(50, [e1, e2]), true, 2), ins = mkDoc('ins', plant(30, [e1, e2]), false, 1);
    cloneCase([vec, ins], { vector: { doc: 0, enzymes: [e1, e2] }, inserts: [{ doc: 1, enzymes: [e1, e2] }] });
    cloneCase([vec, ins], { vector: { doc: 0, enzymes: ['XbaI'] }, insert: { doc: 1, enzymes: [e1, e2] } });
    cloneCase([vec, ins], { vector: { doc: 0, enzymes: [e1, e2] }, insert: { doc: 1, enzymes: ['NotI'] } });
    cloneCase([vec, ins], { vector: { doc: 0, enzymes: [e1, e2] }, insert: { doc: 1, enzymes: ['Nope'] } });
    cloneCase([vec, ins], { vector: { doc: 0, enzymes: [e1] }, insert: { doc: 1, enzymes: [e1] } });
    cloneCase([vec, ins], { vector: { doc: 0, enzymes: [e1, e2] }, insert: { doc: 1, enzymes: [e1, e2] }, inserts: [] }); }
  // several inserts in order
  for (let i = 0; i < 6; i++) {
    const n = int(2, 3), ens = ['EcoRI', 'BamHI', 'XhoI', 'SalI', 'HindIII', 'XbaI'];
    const cuts = [pick(ens)]; while (cuts.length < n + 1) cuts.push(rnd() < 0.15 ? cuts[cuts.length - 1] : pick(ens));
    const vec = mkDoc('vec', plant(int(40, 80), [cuts[0], cuts[n]]), true, int(0, 2));
    const docs = [vec], spec = { vector: { doc: 0, enzymes: [cuts[n], cuts[0]] }, inserts: [] };
    for (let k = 0; k < n; k++) {
      const ens2 = rnd() < 0.85 ? [cuts[k], cuts[k + 1]] : [cuts[k + 1], cuts[k]];
      docs.push(mkDoc('ins' + k, plant(int(20, 50), ens2), false, int(0, 2)));
      spec.inserts.push({ doc: k + 1, enzymes: ens2, name: rnd() < 0.3 ? 'N' + k : undefined, pick: rnd() < 0.15 ? 0 : undefined });
    }
    spec.inserts.forEach(x => { if (x.name === undefined) delete x.name; if (x.pick === undefined) delete x.pick; });
    cloneCase(docs, spec);
  }

  // ── sites at junctions, over rings made from digest pieces ──
  out.junctions = [];
  for (let i = 0; i < 18; i++) {
    const [e1, e2] = pick(PAIRS), vec = mkDoc('vec', plant(int(30, 70), [e1, e2]), true, 0), ins = mkDoc('ins', plant(int(20, 50), [e1, e2]), false, 0);
    const docs = [vec, ins], dv = A.fragmentsFromDigest(vec, [e1, e2]).fragments, di = A.fragmentsFromDigest(ins, [e1, e2]).fragments;
    if (!dv.length || !di.length) continue;
    const vi = int(0, dv.length - 1), ii = int(0, di.length - 1), rings = A.assembleCircular([dv[vi], di[ii]]);
    const names = pick([[e1, e2], [e1], [e1, e2, 'NotI', 'Nope'], []]);
    out.junctions.push({ docs, enzymes: [e1, e2], picks: [vi, ii], names, expected: rings.map(p => ({ positions: C.sitesAtJunctions.length >= 0 ? p.frags.map((f, k) => p.frags.slice(0, k).reduce((t, g) => t + g.top.length, 0)) : [], sites: C.sitesAtJunctions(p, names, null) })) });
  }

  // ── Golden Gate ──
  out.goldenGatePart = [];
  const ggp = spec => out.goldenGatePart.push({ spec, expected: run(() => C.goldenGatePart(spec)) });
  for (const enzyme of ['BsaI', 'BsmBI', 'SapI', 'BbsI', 'EcoRI', 'Nope', 'NotI', 'FokI']) for (const [left, right] of [['AATG', 'GCTT'], ['AAT', 'GCTT'], ['aatg', 'gctt'], ['AATG', 'GCT'], ['AAT', 'GCT'], ['', 'GCTT'], ['AATGG', 'GCTT'], ['AXTG', 'GCTT']]) ggp({ enzyme, cds: randSeq(int(10, 30)), left, right });
  ggp({ enzyme: 'BsaI', cds: 'ATGGGTCTCAAA', left: 'AATG', right: 'GCTT' });
  ggp({ enzyme: 'BsaI', cds: randSeq(12), left: 'AATG', right: 'GCTT', clamp: '' });
  ggp({ enzyme: 'BsaI', cds: randSeq(12), left: 'AATG', right: 'GCTT', clamp: 'gg' });
  ggp({ enzyme: 'BsaI', cds: randSeq(12), left: null, right: 'GCTT' });
  ggp({ enzyme: 'SapI', cds: randSeq(12), left: 'AAT', right: 'GCT', clamp: null });
  out.restrictionInsert = [];
  const rins = spec => out.restrictionInsert.push({ spec, expected: run(() => C.restrictionInsert(spec)) });
  for (const names of [['EcoRI', 'BamHI'], ['EcoRI'], ['EcoRI', 'EcoRI'], ['Nope'], ['EcoRI', 'Nope'], [], ['NotI', 'KpnI'], ['SmaI', 'SmaI'], ['BsaI', 'BsmBI']]) for (const cds of [randSeq(15), 'GGATCCAAAGAATTC', '']) rins({ enzymes: names, cds });
  rins({ enzymes: ['EcoRI', 'BamHI'], cds: randSeq(10), clamp: '' });
  rins({ enzymes: ['EcoRI', 'BamHI'], cds: randSeq(10), clamp: 'ttt' });
  rins({ enzymes: ['EcoRI', 'BamHI'], cds: randSeq(10), clamp: null });

  out.goldenGate = [];
  const ggCase = (docs, spec) => { const r = run(() => C.goldenGate(bind(spec, docs))); out.goldenGate.push({ docs, spec, expected: r.threw ? r : norm(r, docs) }); };
  const OV = ['AATG', 'GCTT', 'TACT', 'CCAA', 'AGGT', 'GGAG', 'CGCT', 'TGCC'];
  // a destination vector whose two sites face outward (so the backbone, not the stuffer, loses them) and parts that carry theirs inward
  const ovOf = (enzyme, k) => { const e = enz.byName[enzyme], len = Math.abs(e.bottom - e.top), ov = []; while (ov.length < k) { const o = randSeq(len); if (o !== rc(o) && !ov.includes(o) && !ov.includes(rc(o))) ov.push(o); } return ov; };
  for (let i = 0; i < 5; i++) {
    const enzyme = pick(["BsaI", "BsmBI", "SapI", "BbsI"]), n = int(2, 4), e = enz.byName[enzyme], ov = ovOf(enzyme, n + 1), pad = "A".repeat(e.top - e.site.length);
    // ring: vector -> part0 (ov0..ov1) -> ... -> part n-1 (..ov n) -> vector
    const vector = mkDoc("dest", randSeq(15) + ov[0] + pad + rc(e.site) + randSeq(8) + e.site + pad + ov[n] + randSeq(15), true, 1);
    const docs = [vector];
    for (let k = 0; k < n; k++) docs.push(mkDoc("part" + k, randSeq(10) + C.goldenGatePart({ enzyme, cds: randSeq(int(8, 25)), left: ov[k], right: ov[k + 1] }).dna + randSeq(10), true, int(0, 2)));
    if (rnd() < 0.25) docs.splice(1, 0, docs.splice(2, 1)[0]);
    ggCase(docs, { enzyme, parts: docs.map((d, k) => Object.assign({ doc: k }, rnd() < 0.2 ? { name: "P" + k } : {})) });
  }
  // hand-made situations: a bad enzyme, an enzyme that is not Type IIS, a part without a site, two pieces with sites, one part only, per-part enzymes, picks, blunt ends
  { const a = mkDoc('a', randSeq(40), true, 0), b = mkDoc('b', randSeq(40) + 'GGTCTC' + 'A' + 'AATG' + randSeq(20) + 'GAGACC' + randSeq(5), true, 1), c = mkDoc('c', randSeq(30) + 'GGTCTC' + 'A' + 'AATG' + randSeq(12) + 'GCTT' + 'T' + 'GAGACC' + randSeq(10), true, 0);
    const docs = [a, b, c];
    ggCase(docs, { enzyme: 'Nope', parts: [{ doc: 0 }, { doc: 1 }] });
    ggCase(docs, { enzyme: 'EcoRI', parts: [{ doc: 0 }, { doc: 1 }] });
    ggCase(docs, { enzyme: 'BsaI', parts: [{ doc: 0 }, { doc: 1 }] });
    ggCase(docs, { enzyme: 'BsaI', parts: [{ doc: 1 }, { doc: 2 }] });
    ggCase(docs, { enzyme: 'BsaI', parts: [{ doc: 2 }] });
    ggCase(docs, { enzyme: 'BsaI', parts: [{ doc: 1, pick: 0 }, { doc: 2, pick: 1 }] });
    ggCase(docs, { enzyme: 'BsaI', parts: [{ doc: 1, enzyme: 'EcoRI' }, { doc: 2 }] });
    ggCase(docs, { enzyme: 'BsaI', parts: [{ doc: 1, enzyme: 'Nope' }, { doc: 2, name: 'named' }] });
    ggCase(docs, { enzyme: 'BsaI', parts: [] });
    ggCase(docs, { enzyme: 'BsaI', parts: [{ doc: 1, enzyme: 'BsmBI' }, { doc: 2 }] }); }
  // palindromic and repeated overhangs, and blunt ends
  for (const [ovs, enzyme] of [[['AATT', 'GCTT', 'AATT'], 'BsaI'], [['AATG', 'AATG', 'GCTT'], 'BsaI'], [['AATG', 'GCTT', 'AATG', 'GCTT'], 'BsaI'], [['GCGC', 'AATG'], 'BsaI'], [['AATG', 'CATT'], 'BsaI']]) {
    const docs = ovs.map((o, k) => mkDoc('q' + k, randSeq(8) + C.goldenGatePart({ enzyme, cds: randSeq(10), left: o, right: ovs[(k + 1) % ovs.length] }).dna + randSeq(8), true, 0));
    ggCase(docs, { enzyme, parts: docs.map((d, k) => ({ doc: k })) });
  }

  // ── overlap assembly ──
  out.overlap = [];
  out.overlapLength = [];
  for (let i = 0; i < 80; i++) {
    const a = randSeq(int(0, 30), 'AC'), b = rnd() < 0.5 ? a.slice(int(0, a.length)) + randSeq(int(0, 10), 'AC') : randSeq(int(0, 30), 'AC'), min = pick([0, 1, 5, 10, 15, undefined]);
    out.overlapLength.push({ a, b, min: min === undefined ? null : min, expected: min === undefined ? null : C.overlapLength(a, b, min) });
  }
  out.overlapLength = out.overlapLength.filter(c => c.min !== null);
  const ovCase = (docs, opts) => {
    const frags = docs.map((d, k) => A.bluntFragment(d, 0, d.seq.length));
    const r = run(() => C.overlapAssemble(frags, opts));
    out.overlap.push({ docs, opts: opts || null, expected: r.threw ? r : norm(r, docs) });
  };
  for (let i = 0; i < 14; i++) {
    const total = int(60, 160), master = randSeq(total), k = int(2, 4), ov = int(8, 20), pieces = [];
    const step = Math.floor(total / k);
    for (let j = 0; j < k; j++) { const start = j * step, end = j === k - 1 ? total + ov : (j + 1) * step + ov; const s = end > total ? master.slice(start) + master.slice(0, end - total) : master.slice(start, end); pieces.push(s); }
    const docs = pieces.map((s, j) => mkDoc('o' + j, rnd() < 0.3 ? rc(s) : s, false, int(0, 2)));
    docs.sort(() => rnd() - 0.5);
    ovCase(docs, pick([{ minOverlap: 8 }, { minOverlap: ov }, { minOverlap: ov + 1 }, undefined, { minOverlap: 8, limit: 1 }, { minOverlap: 8, budget: 3 }]));
  }
  ovCase([mkDoc('s', 'ACGTACGTAAGGCCTTACGTACGTAA', false, 1)], { minOverlap: 4 });
  ovCase([mkDoc('s', 'ACGTACGTAAGGCCTTACGTACGT', false, 1)], { minOverlap: 4 });
  ovCase([mkDoc('s', 'ACGTACGT', false, 0)], { minOverlap: 4 });
  ovCase([], undefined);
  ovCase([mkDoc('a', 'AAAAAAAAAACCCCCCCCCCGGGGGGGGGG', false, 0), mkDoc('b', 'GGGGGGGGGGTTTTTTTTTTAAAAAAAAAA', false, 0)], { minOverlap: 10 });

  // trimFragment and hasSite
  out.trim = [];
  for (let i = 0; i < 30; i++) {
    const doc = mkDoc('t', randSeq(int(20, 60)), rnd() < 0.5, int(0, 2));
    const n = doc.seq.length, from = int(0, n - 1), to = int(0, n);
    let f = A.bluntFragment(doc, from, to);
    let flipped = false;
    if (rnd() < 0.4) { f = A.flip(f); flipped = true; }
    const l = int(0, 6), r = int(0, 6);
    const t = run(() => C.trimFragment(f, l, r));
    out.trim.push({ doc, from, to, flipped, left: l, right: r, expected: t.threw ? t : norm(t, [doc]) });
  }
  out.hasSite = [];
  for (const name of ['EcoRI', 'BsaI', 'NotI', 'BsmBI', 'SapI', 'HindIII', 'BbsI']) for (let i = 0; i < 6; i++) {
    const doc = mkDoc('h', plant(int(20, 50), rnd() < 0.5 ? [name] : []), false, 0), frags = A.fragmentsFromDigest(doc, [name]).fragments.concat([A.bluntFragment(doc, 0, doc.seq.length)]);
    out.hasSite.push({ doc, enzyme: name, expected: frags.map(f => ({ top: f.top, has: C.hasSite(f, enz.byName[name]) })) });
  }
  // an enzyme with a degenerate site
  for (const name of ['BsaI', 'HincII', 'AccI', 'BsrI', 'MwoI', 'BglI']) {
    const e = enz.byName[name]; if (!e) continue;
    const doc = mkDoc('h', randSeq(60), false, 0), fr = A.bluntFragment(doc, 0, 60), seqs = [fr.top, 'GTTAAC' + fr.top, fr.top + 'GTCGAC', 'GCCNNNNNGGC', 'GCCAAAAAGGC'];
    out.hasSite.push({ doc, enzyme: name, tops: seqs, expected: seqs.map(s => { const g = A.makeFragment({ top: s, bot: dna.complement(s), topFrom: 0, botFrom: 0 }); return { top: s, has: C.hasSite(g, e) }; }) });
  }

  // ── primers for overlap assembly (calls into pcr.js / thermo.js are recorded) ──
  out.overlapPrimers = [];
  const calls = {};
  const rec = (obj, name, key, trim) => { const f = obj[name]; obj[name] = (...args) => { const r = f.apply(obj, args); calls[canon(key(args))] = trim ? trim(r) : r; return r; }; return () => { obj[name] = f; }; };
  let curDocs = [];
  const undo = [
    rec(pcr, 'primerPenalty', a => ['pen', a[0], a[1].targetTm, a[1].conditions == null ? null : a[1].conditions, a[2]], r => ({ pen: r.pen, notes: r.notes, tm: r.info.tm })),
    rec(pcr, 'bindingSites', a => ['sites', curDocs.indexOf(a[0]), a[1], a[2].minExact], r => r.length),
    rec(thermo, 'tmOverlap', a => ['tm', a[0], a[1] == null ? null : a[1]], r => r.tm)
  ];
  const dopCase = (docs, pieces, opts) => {
    curDocs = docs;
    const r = run(() => C.designOverlapPrimers(pieces.map(p => Object.assign({}, p, { doc: docs[p.doc] })), opts));
    out.overlapPrimers.push({ docs, pieces, opts: opts || null, expected: r.threw ? r : norm(r, docs) });
  };
  for (let i = 0; i < 5; i++) {
    const k = int(2, 4), docs = [], pieces = [];
    for (let j = 0; j < k; j++) {
      const d = mkDoc('d' + j, randSeq(int(40, 90)), rnd() < 0.3, 0);
      docs.push(d);
      const n = d.seq.length, from = int(0, 6), to = int(n - 8, n);
      pieces.push({ doc: j, from: rnd() < 0.15 && d.circular ? from : from, to: rnd() < 0.15 && d.circular ? from : to, flip: rnd() < 0.3, mode: rnd() < 0.7 ? 'pcr' : 'fixed', name: rnd() < 0.3 ? 'N' + j : undefined });
    }
    pieces.forEach(p => { if (p.name === undefined) delete p.name; });
    dopCase(docs, pieces, pick([undefined, {}, { overlap: 24 }, { overlap: 40, targetTm: 62 }, { minLen: 20, maxLen: 24 }, { overlap: 31, conditions: { na: 50, mg: 2 } }, { targetTm: 70, maxLen: 20 }]));
  }
  { const a = mkDoc('a', randSeq(60), false, 0), b = mkDoc('b', 'N'.repeat(40), false, 0), c = mkDoc('c', a.seq.slice(40) + randSeq(30), false, 0);
    dopCase([a, b], [{ doc: 0, from: 0, to: 60, flip: false, mode: 'pcr' }, { doc: 1, from: 0, to: 40, flip: false, mode: 'pcr' }], undefined);
    dopCase([a, c], [{ doc: 0, from: 0, to: 60, flip: false, mode: 'fixed' }, { doc: 1, from: 0, to: 50, flip: false, mode: 'fixed' }], undefined);
    dopCase([a, c], [{ doc: 0, from: 0, to: 60, flip: false, mode: 'fixed' }, { doc: 1, from: 0, to: 50, flip: false, mode: 'pcr' }], undefined);
    dopCase([a], [{ doc: 0, from: 0, to: 60, flip: false, mode: 'pcr' }], undefined);
    dopCase([a], [], undefined); }
  undo.forEach(u => u());
  out.overlapPrimerCalls = calls;

  // ── TA and blunt insertion ──
  out.endClone = [];
  for (let i = 0; i < 8; i++) {
    const vec = mkDoc('vec', randSeq(int(20, 60)), true, int(0, 3)), ins = mkDoc('ins', randSeq(int(8, 30)), false, int(0, 2)), n = vec.seq.length;
    const from = int(0, n - 1), to = pick([from, int(0, n - 1), Math.min(n - 1, from + int(1, 6))]);
    const spec = { vector: { doc: 0, from, to }, insert: { doc: 1 }, mode: pick(['ta', 'blunt', undefined, 'nonsense']) };
    if (spec.mode === undefined) delete spec.mode;
    const docs = [vec, ins], r = run(() => C.endClone(bind(spec, docs)));
    out.endClone.push({ docs, spec, expected: r.threw ? r : norm(r, docs) });
  }

  // ── ligation ──
  out.ligation = [];
  const lig = [[3000, 50, 500, 3], [5000, 100, 1200, 5], [1, 1, 1, 1], [0, 50, 500, 3], [3000, -1, 500, 3], [3000, 50, NaN, 3], [3000, 50, 500, Infinity], [2686, 25, 800, 0.5], [4300, 33.3, 1000, 2.5], [7.7, 0.01, 1e5, 1e-3]];
  for (let i = 0; i < 40; i++) lig.push([Math.round(rnd() * 9000) + 100, Math.round(rnd() * 2000) / 10, Math.round(rnd() * 5000) + 10, Math.round(rnd() * 100) / 10]);
  for (const [vectorBp, vectorNg, insertBp, ratio] of lig) out.ligation.push({ args: [vectorBp, vectorNg, insertBp, ratio].map(x => (Number.isNaN(x) ? 'NaN' : x === Infinity ? 'Infinity' : x)), expected: C.ligation({ vectorBp, vectorNg, insertBp, ratio }) });

  write('tests/fixtures/parity-cloning-cloning.json', out);
};
