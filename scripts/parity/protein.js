// Parity fixtures for the protein group: protein, protein-calc, protein-charge, protein-heuristics, protein-import, proteolysis,
// aacodes, codon, codonalign and gencode, plus the data tables they need (written to crates/clonebio-core/data/*.json).
//
// Each fixture file is a list of calls { fn, args, out | err }: the real JavaScript was run with `args`; `out` is what it returned
// (NaN and Infinity become null, as JSON.stringify does) or `err` is the message it threw. tests/parity_protein.rs replays every call
// against the Rust and requires the same answer.
'use strict';
const path = require('node:path');
const fs = require('node:fs');

module.exports = ({ write, makeRng, core, root }) => {
  const req = n => require(path.join(core, n + '.js'));
  const dataMod = n => require(path.join(core, '..', 'data', n + '.js'));
  const P = req('protein'), K = req('protein-calc'), H = req('protein-charge'), HE = req('protein-heuristics');
  const PI = req('protein-import'), L = req('proteolysis'), A3 = req('aacodes'), C = req('codon'), CA = req('codonalign');
  const G = req('gencode'), F = req('formats'), dna = req('dna');

  // ── data tables ──
  const pc = dataMod('protein-constants');
  // posPK and negPK are written as ordered pairs: the charge sums in that order, and a JSON object would lose it in Rust
  write('data/protein-constants.json', Object.assign({}, pc, { posPK: Object.entries(pc.posPK), negPK: Object.entries(pc.negPK) }));
  write('data/genetic-codes.json', dataMod('genetic-codes'));
  write('data/codon-usage.json', dataMod('codon-usage'));
  write('data/mass-data.json', dataMod('mass-data'));
  write('data/pka-sets.json', dataMod('pka-sets'));
  write('data/protein-features.json', dataMod('protein-features'));
  write('data/protein-tags.json', dataMod('protein-tags'));
  write('data/blosum62.json', dataMod('blosum62'));
  // the long texts that live inside the modules (rules, sources, method sentences) are taken from the real output
  const strip = (o, ...keys) => { const c = Object.assign({}, o); for (const k of keys) delete c[k]; return c; };
  write('data/protein-texts.json', {
    scales: K.SCALES, sources: K.SOURCES, eps: K.EPS,
    proteases: L.proteases(),
    heuristics: {
      lowComplexity: { method: HE.lowComplexity('').method, params: strip(HE.lowComplexity('').params, 'window', 'trigger') },
      coiledCoil: { method: HE.coiledCoil('').method, params: strip(HE.coiledCoil('').params, 'window', 'minScore') },
      disorder: { method: HE.disorder('').method, params: strip(HE.disorder('').params, 'window') },
      modifications: { method: HE.modifications('').method, catalogue: HE.modifications('').catalogue },
      catalogue: HE.CATALOGUE.map(m => ({ id: m.id, name: m.name, pattern: m.pattern, site: m.site, span: m.span, status: m.status }))
    }
  });

  // Long strings in the arguments are written once, in `s`, and referenced as { "$": index }: it keeps the fixtures small.
  const writePacked = (name, calls) => {
    const table = [], seen = new Map();
    const pack = v => {
      if (typeof v === 'string' && v.length > 24) { if (!seen.has(v)) { seen.set(v, table.length); table.push(v); } return { $: seen.get(v) }; }
      if (Array.isArray(v)) return v.map(pack);
      if (v && typeof v === 'object') { const o = {}; for (const k of Object.keys(v)) o[k] = pack(v[k]); return o; }
      return v;
    };
    write('tests/fixtures/parity-' + name + '.json', { s: table, calls: calls.map(c => Object.assign({}, c, { args: pack(c.args) })) });
  };
  const call = (fn, args, f) => { try { return { fn, args, out: f() }; } catch (e) { return { fn, args, err: e.message }; } };
  const AA = 'ACDEFGHIKLMNPQRSTVWY';
  const JUNK = 'ACDEFGHIKLMNPQRSTVWYacdefghiklmnpqrstvwyXBZUO*-  \n0123éß';

  // ════════ protein, protein-calc, protein-charge ════════
  {
    const rng = makeRng(0x9101);
    const { int, pick, randSeq } = rng;
    const seqs = ['', 'M', 'MK', 'K', 'XXXX', 'CC', 'CCCC', 'KKKK', 'DDDD', 'WWYY', 'mkt ayi 123-ak', 'ACDEFGHIKLMNPQRSTVWY', 'EEEEEE', 'AVILAVIL', '***', 'M*K'];
    for (let i = 0; i < 20; i++) seqs.push(randSeq(i % 9 === 0 ? int(0, 5) : int(1, 200), i % 4 === 3 ? JUNK : AA));
    for (const p of dataMod('protein-features').slice(0, 3)) seqs.push(p.seq);
    seqs.push(fs.readFileSync(path.join(root, 'test/golden/seq/fasta-protein-star-x.faa'), 'utf8'));
    const heavy = new Set(seqs.map((s, i) => i).filter(i => seqs[i].length <= 140).filter((_, k) => k % 6 === 0));
    const calls = [];
    seqs.forEach((text, i) => {
      const c = P.clean(text), s = c.seq;
      calls.push(call('clean', { text }, () => P.clean(text)));
      calls.push(call('properties', { text }, () => P.properties(text)));
      calls.push(call('counts', { seq: s }, () => P.counts(s)));
      calls.push(call('molecularWeight', { seq: s, mono: false }, () => P.molecularWeight(s)));
      calls.push(call('molecularWeight', { seq: s, mono: true }, () => P.molecularWeight(s, true)));
      if (i % 3 === 0 && text.length) calls.push(call('molecularWeight', { seq: text.toUpperCase(), mono: false }, () => P.molecularWeight(text.toUpperCase())));
      for (const pH of [0, 4.05, 7, 9.9, 14, -1]) calls.push(call('charge', { seq: s, pH }, () => P.charge(s, pH)));
      calls.push(call('isoelectricPoint', { seq: s }, () => P.isoelectricPoint(s)));
      calls.push(call('extinction', { seq: s }, () => P.extinction(s)));
      calls.push(call('gravy', { seq: s }, () => P.gravy(s)));
      calls.push(call('instability', { seq: s }, () => P.instability(s)));
      calls.push(call('aliphatic', { seq: s }, () => P.aliphatic(s)));
      for (const window of heavy.has(i) ? [1, 2, 5, 10, 21] : i % 3 === 0 ? [9] : []) calls.push(call('hydropathy', { seq: s, window }, () => P.hydropathy(s, window)));
      if (i % 5 === 0) calls.push(call('hydropathy', { seq: text.toUpperCase(), window: 5 }, () => P.hydropathy(text.toUpperCase(), 5)));

      // protein-calc
      for (const d of [undefined, 'none', 'all', 1, 3.7, -2, 99, 'bogus']) {
        if (i % 3 === 0 && (d === undefined || ['all', 99].includes(d)) || i % 7 === 0) calls.push(call('k.extinction', { text, opts: d === undefined ? {} : { disulfides: d } }, () => K.extinction(text, d === undefined ? undefined : { disulfides: d })));
      }
      if (heavy.has(i) || text.length < 4) calls.push(call('k.indices', { text, opts: {} }, () => K.indices(text)));
      if (heavy.has(i)) {
        calls.push(call('k.indices', { text, opts: { window: 5 } }, () => K.indices(text, { window: 5 })));
        for (const o of [{}, { angle: 160 }, { angle: 100, scale: 'eisenberg' }, { angle: 200.5, scale: 'kd' }, { angle: 100, scale: 'nope' }]) {
          calls.push(call('k.wheel', { text, opts: o }, () => K.wheel(text, o)));
        }
        calls.push(call('k.momentScan', { text, opts: {} }, () => K.momentScan(text)));
        calls.push(call('k.momentScan', { text, opts: { window: 7, angle: 160, scale: 'eisenberg' } }, () => K.momentScan(text, { window: 7, angle: 160, scale: 'eisenberg' })));
      }
      for (const o of [{}, { angle: 160, scale: 'eisenberg' }, { angle: 100, scale: 'eisenberg', from: 2, to: 12 }, { from: 5 }, { to: 8 }, { from: -4 }, { from: 3, to: -2 }, { from: 50, to: 10 }, { angle: 0 }].filter((_, k) => i % 2 === 0 || k < 3)) {
        calls.push(call('k.moment', { text, opts: o }, () => K.moment(text, o)));
      }

      // protein-charge
      for (const id of H.sets().map(s => s.id).concat(['nope'])) {
        for (const pH of [3.3, 8.8]) calls.push(call('h.charge', { text, pH, set: id, opts: {} }, () => H.charge(text, pH, id, {})));
        calls.push(call('h.charge', { text, pH: 7, set: id, opts: { disulfides: 1 } }, () => H.charge(text, 7, id, { disulfides: 1 })));
        if (i % 3 === 0) calls.push(call('h.charge', { text, pH: 9, set: id, opts: { disulfides: 3.9 } }, () => H.charge(text, 9, id, { disulfides: 3.9 })));
        if (i % 3 === 1) calls.push(call('h.charge', { text, pH: 9, set: id, opts: { disulfides: -2 } }, () => H.charge(text, 9, id, { disulfides: -2 })));
        calls.push(call('h.isoelectricPoint', { text, set: id, opts: {} }, () => H.isoelectricPoint(text, id)));
        if (i % 2 === 0) calls.push(call('h.isoelectricPoint', { text, set: id, opts: { disulfides: 2 } }, () => H.isoelectricPoint(text, id, { disulfides: 2 })));
      }
      calls.push(call('h.piRange', { text, opts: {} }, () => H.piRange(text)));
      calls.push(call('h.piRange', { text, opts: { sets: ['grimsley', 'bjellqvist'], disulfides: 1 } }, () => H.piRange(text, { sets: ['grimsley', 'bjellqvist'], disulfides: 1 })));
      if (heavy.has(i)) {
        calls.push(call('h.curve', { text, opts: {} }, () => H.curve(text)));
        calls.push(call('h.curve', { text, opts: { from: 2, to: 11, step: 0.25, sets: ['iep-table'], disulfides: 1 } }, () => H.curve(text, { from: 2, to: 11, step: 0.25, sets: ['iep-table'], disulfides: 1 })));
        calls.push(call('h.curve', { text, opts: { from: 5, to: 4 } }, () => H.curve(text, { from: 5, to: 4 })));
      }
    });
    calls.push(call('h.sets', {}, () => H.sets()));
    calls.push(call('k.concentration', { o: { absorbance: 0.5, extinction: 43824, mass: 25000 } }, () => K.concentration({ absorbance: 0.5, extinction: 43824, mass: 25000 })));
    for (const o of [
      { absorbance: 0.5, extinction: 43824 }, { absorbance: 0.5, extinction: 43824, mass: 25000, pathLength: 0.5, dilution: 10, baseline: 0.02 },
      { absorbance: 1.2, extinction: 0 }, { absorbance: 1.2, extinction: -5 }, { absorbance: 1.2 }, { extinction: 5000 }, { absorbance: 0.3, extinction: 5000, pathLength: 0 },
      { absorbance: 0.3, extinction: 5000, pathLength: -1 }, { absorbance: 0.3, extinction: 5000, baseline: 0.3, mass: 10 }, { absorbance: 0.9, extinction: 1490, mass: 0, dilution: 0 },
      { absorbance: 2, extinction: 33000, mass: 14300.7, pathLength: 0.1, dilution: 2.5, baseline: 0 }
    ]) calls.push(call('k.concentration', { o }, () => K.concentration(o)));
    for (const o of [
      { molar: 1e-5, extinction: 43824 }, { mgPerMl: 1, mass: 25000, extinction: 43824 }, { mgPerMl: 2, mass: 25000, extinction: 43824, pathLength: 0.3 }, { molar: 0, extinction: 100 },
      { mgPerMl: 1, extinction: 5 }, { extinction: 5 }, { molar: 3e-6, extinction: 12345.5, pathLength: 2 }
    ]) calls.push(call('k.absorbanceFor', { o }, () => K.absorbanceFor(o)));
    writePacked('protein', calls);
  }

  // ════════ proteolysis ════════
  {
    const rng = makeRng(0x9102);
    const { int, pick, randSeq } = rng;
    const ids = L.proteases().map(p => p.id);
    const plant = ['KP', 'RP', 'WKP', 'MRP', 'CKD', 'DKD', 'CKH', 'CKY', 'CRK', 'RRH', 'RRR', 'ENLYFQG', 'ENLYFQS', 'ENLYFQP', 'LVPRG', 'IEGR', 'IDGR', 'DDDDK', 'DDDDKP', 'LEVLFQGP', 'LEVLFQGA', 'FP', 'WM', 'MY', 'HD', 'HM', 'HW', 'EP', 'DP', 'MS', 'MT'];
    const seqs = ['', 'K', 'MK', 'KK', 'KPK', 'MKWKPAAR', 'AAAAAKPAAAAA'];
    for (let i = 0; i < 14; i++) {
      let s = randSeq(int(5, 160), i % 5 === 4 ? 'ACDEFGHIKLMNPQRSTVWYXBZ*-1 ' : AA);
      for (let k = int(0, 5); k > 0; k--) { const at = int(0, s.length); s = s.slice(0, at) + pick(plant) + s.slice(at); }
      seqs.push(s);
    }
    seqs.push(dataMod('protein-features')[1].seq.slice(0, 700));
    seqs.push('mkw kpaar');
    const mods = ['phospho', 'acetyl', 'methyl', 'dimethyl', 'trimethyl', 'oxidation', 'hydroxyl', 'carbamidomethyl', 'deamidation', 'formyl', 'amidation', 'pyroglu-q', 'pyroglu-e', 'myristoyl', 'palmitoyl', 'farnesyl', 'gg', 'sulfo', 'nitro'];
    const calls = [];
    calls.push(call('proteases', {}, () => L.proteases()));
    calls.push(call('modifications', {}, () => L.modifications()));
    seqs.forEach((text, i) => {
      calls.push(call('composition', { text }, () => L.composition(text)));
      for (const id of (i % 2 ? ids : ids.slice(0, 3))) {
        calls.push(call('sites', { text, id, opts: {} }, () => L.sites(text, id)));
        if (i % 5 === 0) calls.push(call('sites', { text, id, opts: { ignoreProline: true } }, () => L.sites(text, id, { ignoreProline: true })));
      }
            for (const id of (i % 4 === 0 ? ids : [pick(ids), 'trypsin', 'cnbr'])) {
        const o = pick([{}, { missed: 1 }, { missed: 2, minLength: 4 }, { missed: 0, minLength: 3, maxLength: 30 }, { missed: 1, fixed: ['carbamidomethyl'], charges: [1, 2] }, { missed: 3, fixed: ['phospho', 'oxidation'], charges: [2, 3, 4], ignoreProline: true }, { charges: [] }, { minLength: 50 }]);
        if (text.length < 200 && i % 2 === 0) calls.push(call('digest', { text, id, opts: o }, () => L.digest(text, id, o)));
      }
      const mo = [
        {}, { removeMet: true }, { cTermAmide: true }, { disulfides: 1 }, { disulfides: 2.9, charges: [1, 4] },
        { mods: [{ id: 'phospho', count: 2 }, { id: 'acetyl' }], charges: [2] },
        { mods: [{ id: pick(mods) }, { id: pick(mods), count: int(0, 4) }, { id: pick(mods), count: 40 }], removeMet: true, disulfides: 1 },
        { mods: [{ id: 'pyroglu-q' }, { id: 'pyroglu-e' }, { id: 'nope' }] }, { mods: [{ id: 'sulfo', count: 1.5 }], disulfides: -3 }
      ];
      for (const o of mo) calls.push(call('intactMass', { text, opts: o }, () => L.intactMass(text, o)));
    });
    calls.push(call('sites', { text: 'AAKAA', id: 'nope', opts: {} }, () => L.sites('AAKAA', 'nope')));
    calls.push(call('digest', { text: 'AAKAA', id: 'nope', opts: {} }, () => L.digest('AAKAA', 'nope')));
    calls.push(call('digest', { text: 'AAKAAAAAA', id: 'trypsin', opts: { fixed: ['zzz'] } }, () => L.digest('AAKAAAAAA', 'trypsin', { fixed: ['zzz'] })));
    calls.push(call('digest', { text: 'AAKAAAAAA', id: 'trypsin', opts: { fixed: ['zzz'], minLength: 100 } }, () => L.digest('AAKAAAAAA', 'trypsin', { fixed: ['zzz'], minLength: 100 })));
    // mass(), mz() and formulaText() directly
    const forms = [{ C: 6, H: 12, N: 2, O: 1, S: 0, P: 0 }, { C: 0, H: 0, N: 0, O: 0, S: 0, P: 0 }, { C: 3, H: -2, N: 0, O: 1, S: 1, P: 1 }, { C: 100, H: 1, N: 1, O: 1, S: 1, P: 1 }, { C: 2.5, H: 1, N: 0, O: 0, S: 0, P: 0 }];
    for (const f of forms) {
      calls.push(call('mass', { f, kind: 'mono' }, () => L.mass(f, 'mono')));
      calls.push(call('mass', { f, kind: 'average' }, () => L.mass(f, 'average')));
      calls.push(call('formulaText', { f }, () => L.formulaText(f)));
    }
    for (const [m, z] of [[1000.5, 1], [1000.5, 2], [1000.5, 3], [1000.5, 0], [0, 1], [5000.123456, 25], [1000, -2]]) calls.push(call('mz', { mono: m, z }, () => L.mz(m, z)));
    writePacked('proteolysis', calls);
  }

  // ════════ protein-heuristics ════════
  {
    const rng = makeRng(0x9103);
    const { int, pick, randSeq } = rng;
    const rep = (u, n) => u.repeat(n);
    const seqs = ['', 'MKT', rep('A', 40), rep('Q', 30) + 'MKTAYIAKQRQISFVKSHFSRQ', 'MKTAYIAKQRQISFVKSHFSRQLEERLGLIEVQ'];
    seqs.push('MS' + rep('LKELEKE', 8) + 'GGSTAKV', rep('LAEIEKQ', 12), rep('IAALKEK', 6) + rep('GSGSG', 4), rep('PQSPQSPQSQ', 7), 'NGSNGTNPSNASAAANPTAAQRS', 'GKAAAAS' + 'RSASAP' + 'RKRSTP' + 'GAAAGSAAAAA', 'VILMFYW'.repeat(8));
    for (let i = 0; i < 10; i++) {
      let s = randSeq(int(1, 160), i % 6 === 5 ? 'ACDEFGHIKLMNPQRSTVWYXBZUO*-1 acd' : i % 3 === 0 ? 'KEDRSGPQAS' : AA);
      for (let k = int(0, 4); k > 0; k--) { const at = int(0, s.length); s = s.slice(0, at) + pick(['NASA', 'NGS', 'STAD', 'RRASL', 'KRTS', 'RSASAP', 'RSGSLP', 'GAAAAS', 'GVQDRS', 'VKAE', 'IKQE', 'MKSE', rep('Q', 12), rep('LAEIEKQ', 5)]) + s.slice(at); }
      seqs.push(s);
    }
    seqs.push(dataMod('protein-features')[2].seq.slice(0, 500));
    const calls = [];
    const wins = (a, b) => [undefined, a, b];
    seqs.forEach((text, i) => {
      for (const o of [{}, { window: 8, trigger: 2.5 }, { window: 4, trigger: 1.2 }, { window: 20, trigger: 3 }, { trigger: 2.2 }]) {
        if (i % 3 === 0 || Object.keys(o).length === 0) calls.push(call('lowComplexity', { text, opts: o }, () => HE.lowComplexity(text, o)));
      }
      for (const o of [{}, { window: 14, minScore: 0.3 }, { window: 21, minScore: 0.6 }, { window: 35, minScore: 0.5 }]) {
        if (i % 3 === 1 || Object.keys(o).length === 0) calls.push(call('coiledCoil', { text, opts: o }, () => HE.coiledCoil(text, o)));
      }
      for (const o of [{}, { window: 9 }, { window: 25 }, { window: 61 }].filter((_, k) => k === 0 || i % 3 === k % 3)) calls.push(call('disorder', { text, opts: o }, () => HE.disorder(text, o)));
      if (i % 3 === 0) calls.push(call('modifications', { text }, () => HE.modifications(text)));
    });
    for (const w of [3, 201, 4, 200, 7.5, -1, 0]) calls.push(call('lowComplexity', { text: 'MKTAAAAAAAAAAAAAQQQQ', opts: { window: w } }, () => HE.lowComplexity('MKTAAAAAAAAAAAAAQQQQ', { window: w })));
    for (const w of [13, 14, 200, 201, 20.5]) calls.push(call('coiledCoil', { text: 'MKTAAAAAAAAAAAAAQQQQ', opts: { window: w } }, () => HE.coiledCoil('MKTAAAAAAAAAAAAAQQQQ', { window: w })));
    for (const w of [8, 9, 301, 302, 41.5]) calls.push(call('disorder', { text: 'MKTAAAAAAAAAAAAAQQQQ', opts: { window: w } }, () => HE.disorder('MKTAAAAAAAAAAAAAQQQQ', { window: w })));
    writePacked('protein-heur', calls);
  }

  // ════════ aacodes, codon, gencode ════════
  {
    const rng = makeRng(0x9104);
    const { int, pick, randSeq } = rng;
    const calls = [];
    // aacodes
    const aaIn = ['', 'MAG*', 'maG', 'M A-G 1', 'ABZJUOX*', 'MetAlaGlyTer', 'metalagly', 'ala', 'AlaA', 'MéG', 'ff', 'ß'];
    for (let i = 0; i < 25; i++) aaIn.push(randSeq(int(0, 30), 'ACDEFGHIKLMNPQRSTVWYBZJUOX*-acg 12'));
    for (const t of aaIn) {
      for (const o of [undefined, { sep: '-' }, { sep: ' ' }, { sep: '' }]) calls.push(call('toThree', { seq: t, opts: o || {} }, () => A3.toThree(t, o)));
      calls.push(call('toOne', { text: t }, () => A3.toOne(t)));
    }
    for (let i = 0; i < 25; i++) { // round trips and three-letter noise
      const s = randSeq(int(0, 20), AA + '*BZJUOX'), t = A3.toThree(s, i % 2 ? { sep: '-' } : undefined);
      calls.push(call('toOne', { text: t }, () => A3.toOne(t)));
      calls.push(call('toOne', { text: t.slice(0, -1) }, () => A3.toOne(t.slice(0, -1))));
      calls.push(call('toOne', { text: t.toLowerCase() }, () => A3.toOne(t.toLowerCase())));
    }
    for (let i = 0; i < 25; i++) {
      const s = randSeq(int(0, 60), i % 3 === 0 ? 'ACGTUacgtuNRYn -' : 'ACGT');
      for (const frame of [undefined, 0, 1, 2]) calls.push(call('aa.translate', { seq: s, frame: frame === undefined ? 0 : frame }, () => A3.translate(s, frame)));
    }
    // gencode
    calls.push(call('g.list', {}, () => G.list()));
    for (const id of [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 20, 21, 22, 23, 24, 25, 26, 0, -1]) calls.push(call('g.get', { id }, () => G.get(id)));
    const bases = 'TCAGUtcagNRYKMSWBDHVnx-';
    const allCodons = [];
    for (const a of 'TCAG') for (const b of 'TCAG') for (const c of 'TCAG') allCodons.push(a + b + c);
    const tableIds = G.list().map(t => t.id);
    for (const id of tableIds) {
      calls.push(call('g.allCodons', { table: id }, () => ({ aa: allCodons.map(c => G.codonAa(c, id)), start: allCodons.map(c => G.isStart(c, id)), stop: allCodons.map(c => G.isStop(c, id)) })));
      for (let i = 0; i < 12; i++) {
        const cod = randSeq(int(2, 4), bases);
        calls.push(call('g.codonAa', { codon: cod, table: id }, () => G.codonAa(cod, id)));
        calls.push(call('g.isStart', { codon: cod, table: id }, () => G.isStart(cod, id)));
        calls.push(call('g.isStop', { codon: cod, table: id }, () => G.isStop(cod, id)));
      }
    }
    for (const t of [7, 0, 99]) { calls.push(call('g.codonAa', { codon: 'ATG', table: t }, () => G.codonAa('ATG', t))); calls.push(call('g.isStart', { codon: 'ATG', table: t }, () => G.isStart('ATG', t))); calls.push(call('g.isStart', { codon: 'XXX', table: t }, () => G.isStart('XXX', t))); calls.push(call('g.isStop', { codon: 'TAA', table: t }, () => G.isStop('TAA', t))); calls.push(call('g.translate', { seq: 'ATGAAA', opts: { table: t } }, () => G.translate('ATGAAA', { table: t }))); }
    for (let i = 0; i < 40; i++) {
      const s = randSeq(int(0, 90), i % 4 === 3 ? 'ACGTUNRYacgt' : 'ACGT'), table = pick(tableIds), frame = int(0, 2), toStop = i % 3 === 0;
      calls.push(call('g.translate', { seq: s, opts: { table, frame, toStop } }, () => G.translate(s, { table, frame, toStop })));
      if (i % 5 === 0) calls.push(call('g.translate', { seq: s, opts: {} }, () => G.translate(s)));
    }
    // cds sequences: random documents with features
    const docs = [], feats = [];
    const addDoc = seq => { docs.push({ seq }); return docs.length - 1; };
    for (let d = 0; d < 8; d++) {
      const n = int(60, 400), seq = randSeq(n, d % 5 === 4 ? 'ACGTN' : 'ACGT'), di = addDoc(seq);
      for (let k = 0; k < 8; k++) {
        const nParts = k % 3 === 0 ? 1 : int(2, 4), locs = [];
        let at = int(0, n - 12);
        for (let p = 0; p < nParts; p++) {
          const from = Math.min(n - 1, at), to = Math.min(n, from + int(3, 60));
          const part = { from, to };
          const sr = pick([1, -1, undefined, 0, 1]);
          if (sr !== undefined) part.strand = sr;
          locs.push(part);
          at = Math.min(n - 1, to + int(0, 40));
        }
        if (k === 5) locs[0] = { from: n - int(5, 30), to: int(5, 30), strand: pick([1, -1]) };   // over the origin
        if (k === 6) { for (const l of locs) l.strand = -1; locs.reverse(); }
        const f = { locations: locs, qualifiers: {} };
        const st = pick([1, -1, 0, undefined]); if (st !== undefined) f.strand = st;
        if (k % 2 === 0) f.qualifiers.transl_table = [pick(['1', '2', '11', '5', '99', 'abc', '0x0B', ' 4 ', '1e1', '', '11.5'])];
        if (k % 3 !== 1) f.qualifiers.codon_start = [pick(['1', '2', '3', '0', 'x', '-1', '2abc', ' 3', '9', ''])];
        if (k === 7) f.qualifiers = { transl_table: [], codon_start: [] };
        feats.push({ doc: di, f });
      }
    }
    // real files: every CDS in the golden GenBank files (kept small)
    const gdir = path.join(root, 'test/golden/seq');
    let budget = 120000;
    for (const fn of fs.readdirSync(gdir).filter(f => /\.(gb|gbk)$/.test(f))) {
      let parsed; try { parsed = F.parseGenBank(fs.readFileSync(path.join(gdir, fn), 'utf8')); } catch (e) { continue; }
      for (const doc of parsed) {
        const cds = doc.features.filter(f => f.type === 'CDS').slice(0, 4);
        if (!cds.length || doc.seq.length > budget) continue;
        budget -= doc.seq.length;
        const di = addDoc(doc.seq);
        for (const f of cds) {
          const q = {};
          for (const k of ['transl_table', 'codon_start']) if (f.qualifiers && f.qualifiers[k]) q[k] = f.qualifiers[k];
          const ff = { locations: f.locations, qualifiers: q }; if (f.strand !== undefined) ff.strand = f.strand;
          feats.push({ doc: di, f: ff });
        }
      }
    }
    write('tests/fixtures/parity-gencode-docs.json', docs);
    for (const { doc, f } of feats) {
      const d = docs[doc];
      calls.push(call('g.cdsSequence', { doc, f }, () => G.cdsSequence(d, f)));
      calls.push(call('g.translateCds', { doc, f, opts: {} }, () => G.translateCds(d, f)));
      if (calls.length % 3 === 0) calls.push(call('g.translateCds', { doc, f, opts: { table: pick([1, 2, 11, 4]) } }, () => G.translateCds(d, f, { table: 2 })));
      const cs = G.cdsSequence(d, f);
      for (const off of [0, cs.seq.length - 1, cs.seq.length, int(0, Math.max(0, cs.seq.length))]) calls.push(call('g.cdsToGenomic', { doc, f, offset: off }, () => G.cdsToGenomic(cs, off)));
    }
    // the table passed explicitly: fix up the args that recorded a random pick
    for (const c of calls) if (c.fn === 'g.translateCds' && c.args.opts.table !== undefined) { const d = docs[c.args.doc]; c.args.opts.table = 2; c.out = G.translateCds(d, c.args.f, { table: 2 }); }
    calls.push(call('g.translateCds', { doc: 0, f: feats[0].f, opts: { table: 7 } }, () => G.translateCds(docs[0], feats[0].f, { table: 7 })));
    writePacked('gencode', calls);
  }

  // ════════ codon ════════
  {
    const rng = makeRng(0x9105);
    const { int, pick, randSeq } = rng;
    const orgs = dataMod('codon-usage').map(t => t.id);
    const calls = [];
    calls.push(call('c.list', {}, () => C.list()));
    for (const id of orgs.concat(['nope'])) calls.push(call('c.table', { id }, () => C.table(id)));
    calls.push(call('c.AA_OF', {}, () => C.AA_OF));
    for (let i = 0; i < 40; i++) {
      const s = randSeq(int(0, 300), i % 4 === 0 ? 'ACGTUNacgtn x' : 'ACGT'), id = pick(orgs);
      calls.push(call('c.cai', { seq: s, id }, () => C.cai(s, id)));
      calls.push(call('c.usage', { seq: s }, () => C.usage(s)));
      calls.push(call('c.gc', { s }, () => C.gc(s)));
    }
    calls.push(call('c.cai', { seq: 'ATG', id: 'nope' }, () => C.cai('ATG', 'nope')));
    for (const id of orgs) calls.push(call('c.cai', { seq: 'ATGTGGTAAATGTGG', id }, () => C.cai('ATGTGGTAAATGTGG', id)));
    // codon-biased sequences (every codon the host's favourite) should give 1
    for (const id of ['e_coli', 'human', 'yeast']) { const t = C.table(id); const s = Object.keys(t.byAa).filter(a => a !== '*').map(a => t.byAa[a][0]).join(''); calls.push(call('c.cai', { seq: s, id }, () => C.cai(s, id))); }
    const sites = ['EcoRI', 'BamHI', 'HindIII', 'XbaI', 'NotI', 'BsaI', 'BsmBI', 'MboI', 'HaeIII', 'AluI', 'TaqI', 'NdeI', 'SalI', 'KpnI', 'PstI'];
    const protein = n => randSeq(n, AA);
    const bts = [
      ['MKTAYIAKQRQISFVKSHFSRQLEERLGLIEVQ', {}], ['MKT', { mode: 'weighted', seed: 7 }], ['MKTAYIAKQRQ*', {}], ['', {}], ['*', {}], ['MKTX', {}], ['MK*A', {}], ['MKT**', {}], ['mkt ayi-123', { stop: false }],
      ['MKT', { table: 'nope' }], ['MKTAYIAKQ', { mode: 'weighted', seed: 0 }], ['MKTAYIAKQ', { mode: 'weighted', seed: -5 }], ['MKTAYIAKQ', { mode: 'weighted', seed: 4294967297 }], ['MKTAYIAKQ', { mode: 'weighted', seed: 3.7 }],
      ['MKTAYIAKQ', { mode: 'weighted', minFraction: 0.9, seed: 3 }], ['MKTAYIAKQ', { mode: 'weighted', minFraction: 0, seed: 3 }], ['MKTAYIAKQ', { mode: 'weird' }]
    ];
    for (let i = 0; i < 40; i++) {
      const p = protein(int(1, 50));
      const o = { table: pick(orgs), mode: pick(['most', 'weighted', 'weighted']), seed: int(0, 1000), stop: i % 5 !== 0 };
      if (i % 2 === 0) o.avoid = Array.from({ length: int(1, 3) }, () => pick(sites)).concat(i % 6 === 0 ? ['NotAnEnzyme'] : []);
      if (i % 7 === 0) o.minFraction = pick([0.05, 0.2, 0.3]);
      bts.push([p, o]);
    }
    // four-cutters in a long protein force several swap passes
    for (let i = 0; i < 6; i++) bts.push([protein(int(80, 160)), { table: pick(orgs), mode: 'weighted', seed: i, avoid: ['MboI', 'HaeIII', 'AluI', 'TaqI'].slice(0, 1 + (i % 4)) }]);
    bts.push([protein(120), { table: 'e_coli', mode: 'most', avoid: ['MboI', 'HaeIII', 'AluI'] }]);
    bts.push(['GGGGGGGGGGGGGGGG', { table: 'e_coli', avoid: ['HaeIII'] }]);
    for (const [p, o] of bts) calls.push(call('c.backTranslate', { protein: p, opts: o }, () => C.backTranslate(p, o)));
    writePacked('codon', calls);
  }

  // ════════ codonalign ════════
  {
    const rng = makeRng(0x9106);
    const { rnd, int, pick, randSeq } = rng;
    const calls = [];
    const codons = [];
    for (const a of 'ACGT') for (const b of 'ACGT') for (const c of 'ACGT') codons.push(a + b + c);
    const sense = codons.filter(c => !['TAA', 'TAG', 'TGA'].includes(c));
    const cds = n => Array.from({ length: n }, () => pick(sense)).join('');
    const mutate = (s, rate, indel) => {
      const cs = s.match(/.{3}/g) || [];
      const out = [];
      for (let i = 0; i < cs.length; i++) {
        const r = rnd();
        if (r < rate) out.push(pick(sense));
        else if (r < rate + indel) { /* delete a codon */ }
        else if (r < rate + 2 * indel) { out.push(cs[i]); for (let k = int(1, 3); k > 0; k--) out.push(pick(sense)); }
        else out.push(cs[i]);
      }
      return out.join('');
    };
    const ca = (seqs, o) => calls.push(call('codonAlign', { seqs, opts: o || {} }, () => CA.codonAlign(seqs, o)));
    for (let i = 0; i < 28; i++) {
      const base = cds(int(8, 70)), k = int(2, 6), seqs = [];
      for (let j = 0; j < k; j++) seqs.push(mutate(base, 0.1 + 0.2 * rnd(), 0.03));
      const o = {};
      if (i % 3 === 1) o.table = pick([1, 2, 11, 4]);
      if (i % 4 === 2) o.keepStops = true;
      if (i % 5 === 3) { o.gapOpen = pick([5, 10, 12]); o.gapExtend = pick([0.5, 1, 2]); }
      const decorated = seqs.map((s, j) => {
        let t = s;
        if (i % 6 === 0 && j === 0) t += pick(['TAA', 'TGA', 'TAG']);
        if (i % 7 === 0 && j === 1) t = t.slice(0, t.length - int(1, 2)) + '';
        if (i % 8 === 0 && j === 0) t = t.slice(0, 12) + 'TAA' + t.slice(12);
        if (i % 9 === 0 && j === 1) t = t.toLowerCase().replace(/t/g, 'u');
        if (i % 10 === 0 && j === 0) t = t.replace(/(.{9})/g, '$1 \n1-');
        if (i % 11 === 0 && j === 1) t = t + 'N';
        return t;
      });
      ca(decorated, Object.keys(o).length ? o : undefined);
    }
    // errors and edge cases
    ca([cds(5)]); ca([]); ca(['ATGAAA', '']); ca(['ATGAAA', 'TAA']); ca(['ATGAAA', 'TAAA'], { keepStops: true }); ca(['ATGAAA', 'ATGAAA'], { table: 7 }); ca(['ATGAAA', 'AT']);
    ca(['ATGAAATAA', 'ATGAAATAA'], { keepStops: true }); ca(['ATGAAATAATTT', 'ATGAAATGATTT'], { keepStops: true }); ca(['ATGAAATAATTT', 'ATGAAATGATTT']);
    ca(['ATGAAAAAA', 'ATGAAA']); ca(['ATG', 'ATG', 'ATG']); ca(['xyz123', 'ACGT']);
    ca(Array.from({ length: 41 }, () => cds(6)));
    // long: the profile alignment (under 1500 residues) and the star alignment with its band (over it)
    const longBase = cds(1400);
    ca([mutate(longBase, 0.05, 0.004), mutate(longBase, 0.08, 0.004), mutate(longBase, 0.06, 0.004)]);
    const hugeBase = cds(1750);
    ca([mutate(hugeBase, 0.03, 0.003), mutate(hugeBase, 0.05, 0.003), mutate(hugeBase, 0.04, 0.003)]);
    ca([cds(1650), cds(1700)]);
    ca([mutate(hugeBase, 0.02, 0.002), mutate(hugeBase, 0.02, 0.002)], { gapOpen: 8, gapExtend: 1 });
    // thread() directly
    for (let i = 0; i < 20; i++) {
      const c = cds(int(1, 12)), rows = [];
      let row = ''; for (let k = 0; k < c.length / 3; k++) { if (rnd() < 0.3) row += '-'; row += G_aa(c, k); }
      function G_aa(cc, k) { return require(path.join(core, 'gencode.js')).codonAa(cc.slice(k * 3, k * 3 + 3), 1); }
      if (i % 4 === 3) row += '--';
      const bad = i % 5 === 4;
      const rowsIn = [row, bad ? row + 'A' : row];
      calls.push(call('thread', { rows: rowsIn, coding: [c, c] }, () => CA.thread(rowsIn, [c, c])));
    }
    calls.push(call('thread', { rows: [], coding: [] }, () => CA.thread([], [])));
    writePacked('codonalign', calls);
  }

  // ════════ protein-import ════════
  {
    const rng = makeRng(0x9107);
    const { int, pick, randSeq } = rng;
    const dir = path.join(root, 'test/fixtures/protein-import');
    const files = {};
    for (const f of fs.readdirSync(dir)) files[f] = fs.readFileSync(path.join(dir, f), 'utf8');
    const gdir = path.join(root, 'test/golden/seq');
    for (const f of ['genpept.gp', 'fasta-protein-star-x.faa', 'fasta-single-wrap60.fa', 'empty.fa', 'basic.embl', 'multirecord.gb', 'fasta-multi-wrap60.fa', 'one-base.fa']) files[f] = fs.readFileSync(path.join(gdir, f), 'utf8');
    const calls = [];
    const acc = ['NP_000509.1', 'np_000509', 'XP_123456789', 'YP_1234567.12', 'WP_000001', 'AP_123456', 'NP_12345', 'NP_1234567890', 'AAA12345.1', 'AAA1234567', 'AAA1234', 'AB123456', 'P68871', 'P68871.2', 'Q9Y6K9', 'O00000', 'A0A024R161', 'A2BC19', 'B0SXY5', 'P6887', 'P688711', ' NP_000509.1 ', 'NP 000509', '', '   ', 'NP_000509.', 'NP_000509.1.2', 'NP_000509.x', 'a0a024r161', 'Z9ZZZ9', 'NP_00050a', 'ßAA12345', '1AAA12345', 'GAA12345.1\n', '﻿P68871', 'P68871 ', 'AAAAA12345'];
    for (const a of acc) { calls.push(call('checkAccession', { text: a }, () => PI.checkAccession(a))); calls.push(call('buildRequest', { accession: a }, () => PI.buildRequest(a))); }
    for (let i = 0; i < 40; i++) { const a = randSeq(int(0, 12), 'ABCDNPQRXYZ0123456789._ '); calls.push(call('checkAccession', { text: a }, () => PI.checkAccession(a))); }
    const keyed = files['hbb.keyed.txt'];
    const texts = [];
    for (const [fn, t] of Object.entries(files)) texts.push({ fileName: fn, t });
    const synth = [
      '', '   \n ', '<?xml version="1.0"?><x/>', '<HTML><body>hi</body></HTML>', '<!doctype html>', 'Error: nothing', '  ERROR 12', 'errors are fine', 'Cannot process ID list', 'xx Nothing has been found yy', 'error', 'Error>', 'Errorx',
      'Error: something\nLOCUS foo', 'Error\n>seq\nMKT', keyed.replace(/\n/g, '\r\n'), keyed.replace('147 AA.', '150 AA.'), keyed.replace('147 AA.', '0 AA.'), keyed.replace(/^SQ .*\n/m, ''),
      keyed.replace(/^DE .*\n/gm, ''), keyed.replace(/^AC .*\n/m, ''), keyed.replace(/^OS .*\n/m, ''), keyed.replace(/Full=[^;]*/, 'Full=;'), keyed.replace('RecName', 'SubName'), keyed + '\nextra', keyed.replace('//', ''),
      'ID   X_Y   Reviewed;   5 AA.\nSQ   SEQUENCE\n     MKT AK\n//', 'ID   X_Y   Reviewed;   5 AA.\nSQ   SEQUENCE\n//', 'ID   X  5 AA.\nAC   A1; B2;\nAC   C3;\nDE   RecName: Full=Alpha {ECO:1};\nOS   Homo sapiens.\nOS   (human).\nSQ   SEQ\n  MKTAV\n//',
      'ID   ;  5 AA.\nSQ   x\n  AAAAA\n//', 'ID    X  5 AA.\nSQ   x\n  AAAAA\n//', 'ID   X  5 AA\nSQ   x\n  AAAAA\n//', 'ID   X  A5 AA.\nSQ   x\n  AAAAA\n//', 'ID   X 12 34 AA.\nSQ  x\n  AAAAA\n//',
      '>sp|P1|X test\nMKTAYIAKQR\n', '>a\nMKTAY\n>b\nMKTAYQ\n', '>only dna\nACGTACGTACGTAAAA\n', 'MKTAYIAKQRQISFVKSHFSRQLEERLGLIEVQ', 'LOCUS       X 5 aa            linear   PRI 01-JAN-2000\nORIGIN\n        1 mktay\n//\n',
      'LOCUS       X 5 aa            linear   PRI 01-JAN-2000\nACCESSION   P12345 Q1\nVERSION     P12345.2\nSOURCE      Homo sapiens\n  ORGANISM  Homo sapiens\nORIGIN\n        1 mktay\n//\n'
    ];
    for (const t of synth) texts.push({ fileName: undefined, t });
    for (let i = 0; i < 12; i++) {
      const lines = keyed.split('\n');
      const out = lines.filter(() => rng.rnd() > 0.15).map(l => (rng.rnd() < 0.1 ? l + ' ' + randSeq(int(0, 5), 'AC \t;.{') : l));
      texts.push({ fileName: undefined, t: out.join('\n') });
    }
    const ctxs = [{ via: 'pasted' }, { via: 'efetch', accession: 'NP_000509.1', retrieved: '2026-11-20' }, {}, { via: 'efetch', retrieved: 'junk' }, { accession: 'X1', retrieved: '2026-11-20T10:11:12Z', via: 'pasted' }, { via: 'other', accession: 'Q9' }];
    texts.forEach(({ fileName, t }, i) => {
      for (const ctx0 of i < 12 ? ctxs.slice(0, 3 + (i % 3)) : [ctxs[i % ctxs.length]]) {
        const ctx = Object.assign({}, ctx0); if (fileName && i % 2 === 0) ctx.fileName = fileName;
        // what formats.parse says for the same text, so Rust can be handed it (the formats module is ported on its own)
        let parse;
        try { const r = F.parse(ctx.fileName || 'record.txt', new TextEncoder().encode(t)); parse = { ok: { format: r.format, docs: r.docs, warnings: r.warnings } }; } catch (e) { parse = { err: e.message }; }
        const c = call('parseRecord', { text: t, ctx }, () => PI.parseRecord(t, ctx));
        c.parse = parse;
        calls.push(c);
      }
    });
    writePacked('protein-import', calls);
  }
};
