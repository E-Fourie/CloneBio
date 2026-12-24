// gelmw.js: the SDS-gel size estimate (sequons, calibrate, sizeAt, rfOf, estimate).
// estimate leans on protein.js and proteolysis.js (another group's modules), so its calls into them are recorded here and the Rust test
// replays the answers through a ProteinTools backend: this checks gelmw's own logic exactly, without needing those modules ported yet.
'use strict';

module.exports = ({ write, makeRng, req, run }) => {
  const { rnd, int, pick, randSeq } = makeRng(0x6E1A77);
  const G = req('gelmw');
  const P = req('protein');
  const L = req('proteolysis');
  const out = {};

  // record what gelmw asks of protein.js / proteolysis.js, keyed by the call (keys sorted so Rust can rebuild the same text)
  const canon = v => JSON.stringify(v, (k, x) => (x && typeof x === 'object' && !Array.isArray(x) ? Object.fromEntries(Object.keys(x).sort().map(q => [q, x[q]])) : x));
  const calls = {};
  const wrap = (obj, name, trim) => {
    const f = obj[name];
    obj[name] = (...args) => { const r = f.apply(obj, args); calls[canon([name, args])] = trim ? trim(r) : r; return r; };
    return () => { obj[name] = f; };
  };
  const undo = [
    wrap(P, 'clean'), wrap(P, 'counts'), wrap(P, 'gravy'), wrap(P, 'isoelectricPoint'), wrap(P, 'hydropathy'),
    wrap(L, 'intactMass', r => ({ average: r.average, warnings: r.warnings }))
  ];

  out.thresholds = G.thresholds;
  out.sequons = ['', 'N', 'NAS', 'NPS', 'NAT', 'AANASAAGGSAAK', 'NNSNNT', 'NXS', 'nas', 'NASNAT', 'ANAS', 'NATS'].concat(Array.from({ length: 30 }, () => 'ACDEFGHIKLMNPQRSTVWY'.split('').map(() => pick('NNSTPAG'.split(''))).join('').slice(0, int(0, 20)))).map(s => ({ s, expected: G.sequons(s) }));

  const aa = 'ACDEFGHIKLMNPQRSTVWY'.split('');
  const protein = (n, weights) => { let s = ''; for (let i = 0; i < n; i++) s += weights && rnd() < 0.5 ? pick(weights) : pick(aa); return s; };
  const seqs = ['', 'AANASAAGGSAAK', 'AANPSAAGGSAAK', 'AAAGGSAAK', 'DEDEDEDEDEAAAAKAAAAK'.repeat(2), 'AAAAKAAAA' + 'LLLLLLLLLLLLLLLLLLLLLL' + 'KKAAAA',
    'AANASAAGGSAAK'.repeat(2), 'AACAACAA', 'AAGGSAAK', 'MKKKRRRKKRRKKKRKAAKRK', 'PPPPGPPPPAPPPPG', 'ILVILVILVILVILVILVILVILVILV', 'xx  12 -ab', 'MAAKX*Z', 'N',
    'VLSPADKTNVKAAWGKVGAHAGEYGAEALERMFLSFPTTKTYFPHFDLSHGSAQVKGHGKKVADALTNAVAHVDDMPNALSALSDLHAHKLRVDPVNFKLLSHCLLVTLAAHLPAEFTPAVHASLDKFLASVSTVLTSKYR'];
  for (let i = 0; i < 12; i++) seqs.push(protein(int(5, 200), pick([null, 'DE'.split(''), 'KR'.split(''), 'P'.split(''), 'NST'.split(''), 'LIVFA'.split(''), 'C'.split('')])));
  const optSets = [undefined, {}, { reduced: false }, { reduced: true }, { glycanMass: 3000 }, { mods: [{ id: 'phospho', count: 1 }] }, { mods: [{ id: 'phospho', count: 3 }] },
    { mods: [{ id: 'myristoyl' }] }, { mods: [{ id: 'palmitoyl', count: 2 }, { id: 'phospho', count: 1 }] }, { mods: [{ id: 'farnesyl' }, { id: 'nope' }] }, { removeMet: true }, { glycanMass: 0, reduced: false }];
  out.estimate = [];
  for (const s of seqs) for (const o of [optSets[0], pick(optSets)]) out.estimate.push({ seq: s, opts: o === undefined ? null : o, expected: run(() => G.estimate(s, o === undefined ? undefined : o)) });
  // the text is cleaned inside estimate, so a non-string reaches protein.js too
  for (const s of [null, undefined]) out.estimate.push({ seq: s === null ? { null: true } : { undef: true }, opts: null, expected: run(() => G.estimate(s)) });
  out.estimate = out.estimate.filter(c => !c.seq || typeof c.seq !== 'object');   // null/undefined input is not part of the Rust API (it takes &str)
  out.calls = calls;
  undo.forEach(u => u());

  const cal = [];
  const markerSets = [
    [{ kDa: 100, rf: 0.2 }, { kDa: 10, rf: 0.8 }], [{ kDa: 10, rf: 0.5 }], [], [{ kDa: 10, rf: 0.5 }, { kDa: 20, rf: 0.5 }],
    [{ kDa: 0, rf: 0.2 }, { kDa: 10, rf: 0.8 }], [{ kDa: -5, rf: 0.2 }, { kDa: 10, rf: 0.8 }, { kDa: 30, rf: 0.5 }], [{ kDa: 100, rf: NaN }, { kDa: 10, rf: 0.8 }, { kDa: 50, rf: 0.4 }],
    [{ kDa: 100, rf: 0.2 }, { kDa: 10, rf: 0.2 }], [{ kDa: 100, rf: 0.5 }, { kDa: 10, rf: 0.5 + 1e-17 }],
    [{ kDa: 250, rf: 0.1 }, { kDa: 150, rf: 0.18 }, { kDa: 100, rf: 0.25 }, { kDa: 75, rf: 0.31 }, { kDa: 50, rf: 0.42 }, { kDa: 37, rf: 0.5 }, { kDa: 25, rf: 0.64 }, { kDa: 20, rf: 0.72 }, { kDa: 15, rf: 0.8 }, { kDa: 10, rf: 0.9 }]
  ];
  for (let i = 0; i < 40; i++) {
    const k = int(2, 9), ms = [];
    for (let j = 0; j < k; j++) ms.push({ kDa: Math.round(rnd() * 3000) / 10 + 1, rf: Math.round(rnd() * 1000) / 1000 });
    markerSets.push(ms);
  }
  for (const m of markerSets) {
    const c = run(() => G.calibrate(m));
    const e = { markers: m.map(x => ({ kDa: x.kDa, rf: Number.isNaN(x.rf) ? 'NaN' : x.rf })), expected: c };
    if (c && !c.threw) {
      e.sizeAt = [0, 0.25, 0.5, 0.75, 1, -0.3, 1.4].map(rf => ({ rf, expected: G.sizeAt(c, rf) }));
      e.rfOf = [1, 10, 33.3, 100, 250, 5000].map(k => ({ kDa: k, expected: G.rfOf(c, k) }));
    }
    cal.push(e);
  }
  out.calibrate = cal;
  write('tests/fixtures/parity-cloning-gelmw.json', out);
};
