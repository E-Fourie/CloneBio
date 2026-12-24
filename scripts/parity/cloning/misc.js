// enzymelists, gel, ladders and sizecal: small pure modules, tested over many seeded inputs.
'use strict';

module.exports = ({ write, makeRng, req, run }) => {
  const R = makeRng(0xC10E01);
  const { rnd, int, pick } = R;
  const enz = req('enzymes'), el = req('enzymelists'), gel = req('gel'), ld = req('ladders'), sc = req('sizecal');

  // ── Math.log, Math.exp, Math.log10: gel.rs ports V8's versions and must give the same bits ──
  const math = { ln: [], exp: [], log10: [], tanh: [] };
  const edge = [0, 1, 2, 0.5, 10, 100, 1e-10, 1e-300, 5e-324, 1e300, Math.E, 0.1, 0.9999999, 1.0000001, 3, 7, 1000, 123456.789, 0.693147, 709, 710, -745, -746, -1, -0.5, -20, 1e-5, 2.5e-9];
  const inputs = edge.concat(Array.from({ length: 300 }, () => Math.exp((rnd() - 0.5) * 60)), Array.from({ length: 150 }, () => (rnd() - 0.5) * 50),
    Array.from({ length: 200 }, () => 1 + (rnd() - 0.5) * 2e-5), Array.from({ length: 75 }, () => 1 + (rnd() - 0.5) * 1e-3), Array.from({ length: 150 }, () => Math.pow(2, int(-60, 60)) * (1 + (rnd() - 0.5) * 1e-5)));
  // JSON cannot carry Infinity or NaN: those answers are written as strings
  const enc = v => (Number.isNaN(v) ? 'NaN' : v === Infinity ? 'Infinity' : v === -Infinity ? '-Infinity' : v);
  for (const x of inputs) {
    math.ln.push([x, enc(Math.log(x))]); math.exp.push([x, enc(Math.exp(x))]); math.log10.push([x, enc(Math.log10(x))]);
    if (Math.abs(x) < 30) math.tanh.push([x, enc(Math.tanh(x))]);
  }
  write('tests/fixtures/parity-cloning-math.json', math);

  // ── enzymelists ────────────────────────────────────────────
  const names = enz.catalog.map(e => e.name);
  const seps = [' ', ', ', ';', ' + ', '\n', '\t', ',,', ' ', '　', ' ; ', '+', ' ', '﻿', '\u0085'];
  const words = ['NotAnEnzyme', 'foo', 'ecori', 'BAMHI', 'hindiii', '', '1', 'XbaI', 'xbai'];
  const parseCases = [];
  for (let i = 0; i < 80; i++) {
    const k = int(0, 8), toks = [];
    for (let j = 0; j < k; j++) { const t = rnd() < 0.2 ? pick(words) : pick(names); toks.push(rnd() < 0.3 ? t.toLowerCase() : rnd() < 0.2 ? t.toUpperCase() : t); }
    let text = ''; toks.forEach((t, j) => { text += (j ? pick(seps) : (rnd() < 0.2 ? pick(seps) : '')) + t; });
    parseCases.push({ text, expected: el.parse(text) });
  }
  for (const text of [null, undefined, '', ' ', 'EcoRI', 'EcoRI EcoRI ecori', 'a,b;c+d', 'EcoRI,BamHI HindIII']) parseCases.push({ text: text === undefined ? null : text, expected: el.parse(text) });
  const optionCases = [];
  const ids = ['unique6', 'unique', 'dual', 'preset', 'gg', 'neb', 'nope'];
  for (let i = 0; i < 30; i++) {
    const hidden = rnd() < 0.2 ? null : Array.from({ length: int(0, 4) }, () => pick(ids));
    const custom = rnd() < 0.2 ? null : Array.from({ length: int(0, 3) }, (_, j) => ({ id: 'c' + int(1, 99), name: pick(['My list', 'Cloning', 'Ünï', 'x']) }));
    optionCases.push({ hidden, custom, expected: el.options(hidden || undefined, custom || undefined) });
  }
  write('tests/fixtures/parity-cloning-enzymelists.json', { builtin: el.BUILTIN, gg: el.GG, parse: parseCases, options: optionCases });

  // ── gel ────────────────────────────────────────────────────
  const gelOut = { ladders: gel.LADDERS.map(l => gel.ladderLane(l)), gels: gel.GELS, lead: gel.LEAD, tail: gel.TAIL };
  gelOut.ladderById = ['', 'neb-1kb', 'lambda-hindiii', 'nope', undefined].map(id => ({ id: id === undefined ? null : id, expected: gel.ladderById(id).id }));
  gelOut.gelFor = [0, 0.1, 0.5, 0.6, 0.85, 1, 1.1, 1.35, 1.75, 2.5, 5, -1, 0.6000001].map(p => ({ percent: p, expected: gel.gelFor(p) }));
  const percents = [0.5, 0.7, 1, 1.2, 1.5, 2, 3];
  gelOut.migration = [];
  for (let i = 0; i < 200; i++) {
    const size = i < 40 ? [0, -5, 1, 2, 3, 10, 49, 50, 99, 100, 200, 400, 500, 800, 1000, 2000, 3000, 7000, 10000, 12000, 30000, 1e5, 1e6, 1e7, 0.5, 1e9][i % 26] : Math.round(Math.exp(rnd() * 12));
    const pc = i % 3 === 0 ? pick(percents) : Math.round(rnd() * 400) / 100;
    gelOut.migration.push({ size, percent: pc, expected: gel.migration(size, pc) });
  }
  gelOut.mergeBands = [];
  for (let i = 0; i < 40; i++) {
    const items = Array.from({ length: int(0, 8) }, () => {
      const it = { size: rnd() < 0.2 ? Math.round(rnd() * 300) / 10 - 5 : int(0, 12) * 100 + (rnd() < 0.3 ? 0.4 : 0) };
      if (rnd() < 0.6) it.count = pick([0, 1, 2, 3, 2.5]);
      return it;
    });
    gelOut.mergeBands.push({ items, expected: gel.mergeBands(items), withIntensity: [undefined, 0, 0.3, 1].map(f => ({ floor: f === undefined ? null : f, expected: gel.withIntensity(gel.mergeBands(items), f) })) });
  }
  gelOut.withIntensityEmpty = gel.withIntensity([]);
  gelOut.layout = [];
  for (let i = 0; i < 30; i++) {
    const lanes = Array.from({ length: int(1, 3) }, (_, j) => ({ label: 'L' + j, kind: pick(['ladder', 'sample']), bands: gel.mergeBands(Array.from({ length: int(0, 6) }, () => ({ size: int(20, 20000) }))).map(b => ({ size: b.size, count: b.count, mass: b.mass, intensity: 0.5 })) }));
    const pc = pick(percents), spread = pick([undefined, 1, 0, -1, 0.5, 1.7, 3, 10]);
    gelOut.layout.push({ lanes, percent: pc, spread: spread === undefined ? null : spread, expected: gel.layout(lanes, pc, spread) });
  }
  const sizeTexts = ['1000, 500; 250 100', '1k 2.5K', '0x10 5', '1e3 2E2', 'Infinity -Infinity', '-5 0 1', 'abc 12abc', '', '   ', ',;', 'k K', '10000000 10000001', '0.4 0.5', '1.5 1.4999', '1,2;3\n4\t5', '.5k 5.k', '1_000', '+7', '0b11 0o17', '1 2 3﻿4\u00855', '١٢٣', '1e', '1e+3', 'NaN', '1kk', 'k1', '12.5K'];
  gelOut.parseSizes = sizeTexts.concat([null, undefined]).map(t => ({ text: t === undefined ? null : t, expected: gel.parseSizes(t) }));
  write('tests/fixtures/parity-cloning-gel.json', gelOut);

  // ── ladders ────────────────────────────────────────────────
  const ldOut = { library: ld.library() };
  const base = { id: 'x', name: 'X', unit: 'bp', sizes: [300, 200, 100], verified: false, source: null };
  const probs = [base, null, 5, {}, Object.assign({}, base, { id: '' }), Object.assign({}, base, { id: 5 }), Object.assign({}, base, { name: '' }), Object.assign({}, base, { unit: 'mm' }),
    Object.assign({}, base, { sizes: [100] }), Object.assign({}, base, { sizes: 'abc' }), Object.assign({}, base, { sizes: [300, 0, 100] }), Object.assign({}, base, { sizes: [100, 200] }), Object.assign({}, base, { sizes: [100, 100, 50] }),
    Object.assign({}, base, { sizes: [300, -1] }), Object.assign({}, base, { verified: true }), Object.assign({}, base, { verified: true, source: '   ' }), Object.assign({}, base, { verified: true, source: 'sheet' }), Object.assign({}, base, { verified: 'yes' }),
    Object.assign({}, base, { verified: undefined }), Object.assign({}, base, { sizes: [300, 200, 200, 300, 100] }), Object.assign({}, base, { sizes: [5, 4, 4, 9] }), Object.assign({}, base, { sizes: [300, null, 1] })];
  ldOut.problems = probs.map(e => ({ entry: e === undefined ? null : e, expected: ld.problems(e) }));
  ldOut.fromUser = [['My ladder 2', '100, 500 250;1000', 'bp'], ['k', '70 55 40', 'kDa'], ['a', '100'], ['a', '100 100 50'], ['a', '100 abc 50'], ['a', '100 -5'], [null, '3 2', 'x'], ['  --Ünï  ', '3 2'], ['', '3 2'], ['A B!', '1e3 5'], ['n', '0 5'], ['n', ''], ['n', null], ['n', '5,5'], ['n', '7 Infinity'], ['n', '0x10 8']]
    .map(([name, text, unit]) => ({ name, text, unit: unit === undefined ? null : unit, expected: ld.fromUser(name, text, unit) }));
  ldOut.nearest = [];
  for (let i = 0; i < 40; i++) {
    const sizes = Array.from({ length: int(0, 8) }, () => int(1, 5000));
    const size = rnd() < 0.5 ? int(1, 8000) : sizes.length ? pick(sizes) : 100;
    ldOut.nearest.push({ size, sizes, expected: ld.nearest(size, sizes) });
  }
  ldOut.assign = [];
  const lad = [1000, 700, 500, 300, 200, 100];
  const rfOf = s => 0.1 + 0.25 * Math.log10(1000 / s);
  const pushAssign = (positions, sizes, opts) => ldOut.assign.push({ positions, sizes, opts: opts || null, expected: run(() => ld.assign(positions, sizes, opts)) });
  pushAssign([1000, 500, 300, 100].map(rfOf).reverse(), lad.slice().reverse());
  pushAssign([0.2, 0.6], lad); pushAssign([0.2], lad); pushAssign([], lad); pushAssign([0.2, 0.2], lad); pushAssign([0.1, 0.2, 0.3], [5, 4]);
  pushAssign([0.1, 0.2, 0.3, 0.4, 0.5], Array.from({ length: 40 }, (_, i) => 4000 - i * 90), { maxCombinations: 10 });
  pushAssign([0.9, 0.5, 0.1], [100, 200, 400]); pushAssign([0.5, 0.1], [100, 100]); pushAssign(null, null); pushAssign([0.1, 0.5, 0.9], lad.concat([0, -3]));
  pushAssign([0.1, 0.3, 0.5, 0.7].map(x => x), [1000, 500, 250, 125]);
  for (let i = 0; i < 40; i++) {
    const m = int(3, 9), n = int(2, Math.min(m, 6));
    const sizes = Array.from({ length: m }, (_, k) => Math.round(5000 * Math.pow(0.7, k) * (0.9 + 0.2 * rnd())));
    const chosen = sizes.slice().sort((a, b) => b - a).filter(() => true);
    const idx = new Set(); while (idx.size < n) idx.add(int(0, m - 1));
    const seen = [...idx].sort((a, b) => a - b).map(k => chosen[k]);
    const noise = pick([0, 0, 0.001, 0.02, 0.1]);
    const positions = seen.map(s => 0.05 + 0.2 * Math.log10(5000 / s) + (rnd() - 0.5) * noise);
    pushAssign(positions.sort(() => rnd() - 0.5), sizes.sort(() => rnd() - 0.5));
  }
  write('tests/fixtures/parity-cloning-ladders.json', ldOut);

  // ── sizecal ────────────────────────────────────────────────
  const scOut = { models: sc.MODELS.map(m => ({ id: m.id, label: m.label, min: [undefined, 2, 3].map(d => m.minMarkers(d)) })), warnings: sc.WARNINGS, fits: [] };
  const plain = f => f && f.predict ? f : f;
  const pushFit = (markers, model, opts, rfs) => {
    const out = run(() => { const f = sc.fit(markers, model, opts); return f; });
    const r = rfs || [-0.2, 0, 0.1, 0.25, 0.5, 0.75, 0.9, 1, 1.3];
    scOut.fits.push({ markers, model: model === undefined ? null : model, opts: opts === undefined ? null : opts, rfs: r, expected: out.threw || out.error || !out.predict ? out : Object.assign({}, out, { predict: undefined }), predicted: out.predict ? out.predict(r) : null });
  };
  const EXACT = [{ rf: 0.2, size: 1000 }, { rf: 0.5, size: 100 }, { rf: 0.8, size: 10 }];
  for (const model of ['piecewise', 'loglinear', 'polynomial', undefined, 'nope']) { pushFit(EXACT, model); pushFit(EXACT.slice(0, 2), model); pushFit(EXACT.slice(0, 1), model); pushFit([], model); pushFit(null, model); }
  pushFit(EXACT, 'polynomial', { degree: 3 }); pushFit(EXACT.concat([{ rf: 0.9, size: 8 }]), 'polynomial', { degree: 3 });
  pushFit([{ rf: 0.3, size: 100 }, { rf: 0.3, size: 90 }, { rf: 0.5, size: 50 }], 'loglinear');
  pushFit([{ rf: 0.3, size: 100 }, { rf: 0.3, size: 90 }], 'loglinear');
  pushFit([{ rf: 0.2, size: 10 }, { rf: 0.5, size: 100 }, { rf: 0.8, size: 1000 }], 'loglinear');
  pushFit([{ rf: 0.2, size: 10 }, { rf: 0.5, size: 100 }, { rf: 0.8, size: 1000 }], 'polynomial');
  pushFit([{ rf: 0.1, size: 100 }, { rf: 0.3, size: 10 }, { rf: 0.5, size: 200 }, { rf: 0.7, size: 5 }, { rf: 0.9, size: 300 }], 'polynomial', { degree: 3 });
  pushFit([{ rf: 0.1, size: 100 }, { rf: 0.3, size: 10 }, { rf: 0.5, size: 200 }, { rf: 0.7, size: 5 }], 'loglinear');
  pushFit([{ rf: 'x', size: 100 }, { rf: 0.3, size: -1 }, null, { rf: 0.1, size: 200 }, { rf: 0.2, size: 50 }, { rf: 0.4, size: 5 }], 'piecewise');
  for (let i = 0; i < 60; i++) {
    const n = int(2, 9), model = pick(['piecewise', 'loglinear', 'polynomial']), noise = pick([0, 0.01, 0.1, 0.5, 2]);
    const markers = [];
    for (let k = 0; k < n; k++) { const rf = Math.round((0.05 + 0.9 * rnd()) * 1000) / 1000; markers.push({ rf, size: Math.max(1, Math.round(Math.exp(7 - 6 * rf + (rnd() - 0.5) * noise) * 10) / 10) }); }
    if (rnd() < 0.15) markers.push(Object.assign({}, markers[0]));
    pushFit(markers, model, model === 'polynomial' && rnd() < 0.5 ? { degree: 3 } : undefined);
  }
  write('tests/fixtures/parity-cloning-sizecal.json', scOut);
};
