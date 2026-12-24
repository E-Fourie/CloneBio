// Parity fixtures for the primers group: thermo, primers, primerdesign, primerspec, primerlist, primeralign, pcr,
// mutagenesis, fold, overlapdesign, degenerate, calc. Run through scripts/rust-parity-gen.js.
//
// Every fixture file is { defs, <function name>: [ { in, out } ] }. `out` is what the JavaScript returned, or
// { $err: message } when it threw. Large subtrees that repeat (the default conditions, the assumption lines, ...) are
// stored once in `defs` and referenced as "$$def:N"; the Rust test puts them back before comparing.
// NaN and Infinity are null here (JSON), exactly as JSON.stringify of the JS result would give.
'use strict';
const fs = require('node:fs');
const path = require('node:path');

module.exports = ({ write, makeRng, core, root }) => {
  const R = n => require(path.join(core, n + '.js'));
  const thermo = R('thermo'), primers = R('primers'), fold = R('fold'), pcr = R('pcr'), align = R('primeralign'), plist = R('primerlist');
  const design = R('primerdesign'), spec = R('primerspec'), mut = R('mutagenesis'), ov = R('overlapdesign'), deg = R('degenerate'), calc = R('calc');
  const dna = R('dna'), formats = R('formats');
  const attempt = f => { try { return f(); } catch (e) { return { $err: e.message }; } };
  const rec = (list, input, f) => { list.push({ in: input, out: attempt(f) }); };

  // ── packing: repeated large subtrees are stored once ──
  function pack(file) {
    const counts = new Map();
    const walk = v => {
      if (v && typeof v === 'object') {
        const key = JSON.stringify(v);
        if (key.length >= 150) counts.set(key, (counts.get(key) || 0) + 1);
        for (const k of Object.keys(v)) walk(v[k]);
      }
    };
    walk(file);
    const ids = new Map(), defs = [];
    const subst = v => {
      if (v && typeof v === 'object') {
        const key = JSON.stringify(v);
        if ((counts.get(key) || 0) >= 2) {
          if (!ids.has(key)) { ids.set(key, defs.length); defs.push(null); defs[ids.get(key)] = JSON.parse(key); }
          return '$$def:' + ids.get(key);
        }
        if (Array.isArray(v)) return v.map(subst);
        const o = {};
        for (const k of Object.keys(v)) o[k] = subst(v[k]);
        return o;
      }
      return v;
    };
    // defs themselves may contain smaller repeated subtrees; keep them whole (they are stored once anyway)
    const body = subst(JSON.parse(JSON.stringify(file)));
    return Object.assign({ defs }, body);
  }
  const out = (name, file) => { write('tests/fixtures/parity-primers-' + name + '.json', pack(file)); };

  const rng = makeRng(0x7117e);
  const { rnd, int, pick, randSeq } = rng;
  const rc = dna.reverseComplement;
  const mutate = (s, k, r = rng) => { let a = s.split(''); for (let i = 0; i < k; i++) { const p = r.int(0, a.length - 1); a[p] = r.pick('ACGT'.split('').filter(c => c !== a[p])); } return a.join(''); };
  const indel = (s, r = rng) => { const p = r.int(1, Math.max(1, s.length - 2)); return r.rnd() < 0.5 ? s.slice(0, p) + s.slice(p + 1) : s.slice(0, p) + r.pick('ACGT'.split('')) + s.slice(p); };

  // real sequences from the golden corpus, for templates
  const golden = [];
  for (const f of ['small-circular.gb', 'dam-dcm.gb', 'origin-span.gb', 'repeats.gb', 'no-sites.gb', 'linear-joins.gb']) {
    try {
      const r = formats.parse(f, fs.readFileSync(path.join(root, 'test', 'golden', 'seq', f)));
      for (const d of r.docs || []) if (d.seq && d.seq.length) golden.push(d);
    } catch (e) { /* a file the reader refuses is simply not used */ }
  }

  // ───────────────────────── constants ─────────────────────────
  out('consts', {
    consts: [{
      in: null,
      out: {
        NN: thermo.NN, DEFAULT_CONDITIONS: thermo.DEFAULT_CONDITIONS, PRESETS: thermo.PRESETS, MODEL_IDS: thermo.MODEL_IDS, SALT_MODELS: thermo.SALT_MODELS,
        STRAND_MODELS: thermo.STRAND_MODELS, EXPERIMENTAL: thermo.EXPERIMENTAL, ADDITIVE_DEFAULTS: thermo.ADDITIVE_DEFAULTS, ADDITIVE_RANGES: thermo.ADDITIVE_RANGES,
        MG_DNTP_K: thermo.MG_DNTP_K, MG_DNTP_K_CHECK: thermo.MG_DNTP_K_CHECK,
        foldLimits: fold.LIMITS, foldLoop: fold.LOOP, mutLimits: mut.LIMITS, mutMethods: mut.METHODS, mutLabel: mut.LABEL, overlapLimits: ov.LIMITS, overlapPresets: ov.PRESETS,
        degLimits: deg.LIMITS, degSchemes: deg.SCHEMES, degAmino: deg.AMINO, specLimits: spec.LIMITS, specScope: spec.SCOPE_TEXT, designDefaults: design.DEFAULTS, designRules: design.RULES, bpMass: calc.BP_MASS,
        plistColor: plist.PRIMER_COLOR
      }
    }]
  });
  // the data tables the Rust crate embeds (exported straight from the JS, so they cannot drift)
  write('data/thermo-presets.json', thermo.PRESETS);
  write('data/overlap-presets.json', ov.PRESETS);
  write('data/degenerate-schemes.json', deg.SCHEMES);

  // ───────────────────────── thermo ─────────────────────────
  {
    const f = { normalise: [], applyChange: [], toStored: [], tm: [], describe: [], detailLines: [], noteHtml: [], tipText: [], annealing: [], tmPrimer: [], tmOverlap: [], misc: [], primer3: [] };
    const conds = [null, {}, { mono: 20, mg: 3, dntp: 1, conc: 1000 }, { mono: 100 }, { mg: 0, dntp: 0 }, { mono_mM: 50, mg_mM: 2.5, dntp_mM: 0.8, primer_nM: 500 },
      { saltModel: 'sl98-vonahsen' }, { saltModel: 'sl98-mono-only', tris_mM: 20 }, { saltModel: 'owczarzy', mg: 3 }, { saltModel: 'bogus' },
      { strandModel: 'primerExcess', template_nM: 100 }, { strandModel: 'primerExcess', template_nM: 5000 }, { strandModel: 'equimolar' }, { strandModel: 'x' },
      { freeMg: 'equilibrium' }, { freeMg: 'equilibrium', mg: 5, dntp: 0.2, mgDntpK_perM: 1e5 }, { freeMg: 'other' },
      { additives: { dmso_pct: 5 } }, { additives: { formamide_pct: 10, dmso_pct: 2 } }, { additives: { dmso_pct: 3, customShiftPerPct: -0.8 } },
      { additives: { customShiftPerPct: null, dmso_pct: '4' } }, { additives: 'junk' }, { additives: { dmso_pct: 'x', formamide_pct: -2 } },
      { preset: 'generic-taq' }, { preset: 'generic-taq-highmg' }, { preset: 'generic-proofreading' }, { preset: 'reference-1M' }, { preset: 'custom' }, { preset: 'nope' }, { preset: 'generic-taq', mg: 3 },
      { mono: '50', mg: '1.5', dntp: '0.8', conc: '500' }, { mono: 'abc' }, { mono: null }, { mono: -5 }, { mono: 0, mg: 0 }, { primer_nM: 0 }, { primer_nM: -1 }, { conc: 5 }, { conc: 20000 },
      { overlapConc_nM: 200 }, { overlapConc_nM: null }, { overlapConc_nM: 0 }, { overlapConc_nM: 'abc' }, { tris_mM: 50, mono: 0, mg: 0, dntp: 0 }, { mono: 1500 }, { mono: 10, mg: 0, dntp: 0 },
      { mg: 15, dntp: 0.2 }, { mono: true }, 5, 'str', [1], { mono_mM: 30, mono: 99 }, { template_nM: 'x' }, { mgDntpK_perM: 'abc' }, { mgDntpK_perM: null },
      { mono: ' 40 ', mg: '', dntp: '0x10' }, { mono: '1e2', mg: '  ' }, { mono: [] }, { mono: [7] }, { mono: {} }, { mono: 'Infinity' }, { mono: '-Infinity' }, { mono: '+.5' }, { mono: '5.' },
      { saltModel: 'owczarzy', mono: 50, mg: 0.5, dntp: 0.8 }, { saltModel: 'owczarzy', mono: 5, mg: 10, dntp: 0 }, { saltModel: 'owczarzy', mono: 0, mg: 2, dntp: 0 }, { saltModel: 'owczarzy', mono: 200, mg: 0.1, dntp: 0 },
      { saltModel: 'owczarzy', mono: 20, mg: 1.5, dntp: 0 }];
    for (const c of conds) { rec(f.normalise, c, () => thermo.normaliseConditions(c)); rec(f.toStored, c, () => thermo.toStored(c)); }
    const patches = [{}, { preset: 'generic-taq' }, { preset: 'generic-proofreading' }, { preset: 'reference-1M' }, { preset: 'custom' }, { mono_mM: 75 }, { mg_mM: 2.5 }, { saltModel: 'sl98-vonahsen' }, { strandModel: 'equimolar' },
      { additives: { dmso_pct: 3 } }, { additives: { formamide_pct: 1.5, dmso_pct: 0 } }, { freeMg: 'equilibrium' }, { primer_nM: 250 }, { tris_mM: 10 }, { mono: 99 }, { overlapConc_nM: 100 }];
    for (let i = 0; i < 40; i++) { const a = pick(conds), p = pick(patches); rec(f.applyChange, { current: a, patch: p }, () => thermo.applyChange(a, p)); }
    rec(f.applyChange, { current: null, patch: null }, () => thermo.applyChange(null, null));

    const seqs = ['', 'A', 'AC', 'GC', 'AT', 'GCGC', 'ATAT', 'GTAAAACGACGGCCAGT', 'acgtacgtagctagcta', ' ACG T ACGTACGT ', 'ACGUACGUACGU', 'NNNNNNNNNN', 'ACGTNACGTACGT', 'GAATTCGAATTC', 'CCCCCCCCCCCCCCCCCCCC',
      'ATATATATATATATATATAT', 'GGGGGGGGGG', 'AAAAAAAA', 'CGCGCGCG', 'TTTTTTTTTT', 'ACGTACGT', 'GCATGC', 'ACGT', 'ACG', 'AGCT'];
    for (let i = 0; i < 70; i++) seqs.push(randSeq(int(2, 130), i % 5 === 0 ? 'GC' : 'ACGT'));
    seqs.push('ACGT\tACGT\nACGT', 'ΑCGT', 'ß', 'aCgT acgt ');
    const optsList = [undefined, { role: 'binding' }, { role: 'full', from: 3 }, { role: 'overlap' }, { upperBound: true }, { role: 'binding', from: 5, upperBound: true }, { role: 'other' }];
    for (let i = 0; i < 70; i++) {
      const s = i < seqs.length ? seqs[i] : pick(seqs), c = pick(conds), o = pick(optsList);
      rec(f.tm, { seq: s, cond: c, opts: o }, () => thermo.tm(s, c, o));
    }
    // every condition against a handful of sequences
    for (const c of conds) for (const s of ['GTAAAACGACGGCCAGT', 'GAATTCGAATTC', 'ACGTACGTAGCTAGCTAGCTACGGATCCAGTCAGTCAGT']) rec(f.tm, { seq: s, cond: c }, () => thermo.tm(s, c));
    // the Primer3 reference oligos (test/fixtures/primer3-tm.json): same arithmetic as the JS, bit for bit
    const p3 = JSON.parse(fs.readFileSync(path.join(root, 'test', 'fixtures', 'primer3-tm.json'), 'utf8'));
    for (const c of p3) { const cond = Object.assign({ saltModel: 'sl98-vonahsen' }, c.cond); rec(f.primer3, { seq: c.seq, cond, primer3: c.tm }, () => thermo.tm(c.seq, cond).tm); }
    // also the Owczarzy (default) model on the same oligos
    for (const c of p3) rec(f.tm, { seq: c.seq, cond: c.cond }, () => thermo.tm(c.seq, c.cond));

    // words
    for (let i = 0; i < 30; i++) {
      const c = pick(conds), s = pick(seqs), o = pick(optsList), role = pick([undefined, 'binding', 'full', 'overlap', 'weird']);
      const res = thermo.tm(s, c, o);
      rec(f.describe, { seq: s, cond: c, opts: o, withResult: i % 3 !== 0, role }, () => thermo.describeConditions(c, i % 3 !== 0 ? res : null, role));
      rec(f.detailLines, { seq: s, cond: c, opts: o, withResult: i % 3 !== 0 }, () => thermo.detailLines(i % 3 !== 0 ? res : null, c));
      rec(f.noteHtml, { seq: s, cond: c, opts: o, withResult: i % 2 === 0, role }, () => thermo.noteHtml(c, role, i % 2 === 0 ? res : null));
      rec(f.tipText, { seq: s, cond: c, opts: o, withResult: i % 2 === 1 }, () => thermo.tipText(c, i % 2 === 1 ? res : undefined));
    }
    for (const c of conds) rec(f.misc, { fn: 'assumptions', cond: c }, () => thermo.describeAssumptions(c));
    for (const c of conds) { rec(f.misc, { fn: 'additiveShift', cond: c }, () => thermo.additiveShift(c)); rec(f.misc, { fn: 'effectiveMonovalent', cond: c }, () => thermo.effectiveMonovalent(c)); rec(f.misc, { fn: 'freeMg', cond: c }, () => thermo.freeMg(thermo.normaliseConditions(c))); }
    for (let i = 0; i < 40; i++) { const gcp = rnd() * 100, len = int(1, 5000), c = pick(conds); rec(f.misc, { fn: 'longDnaTm', gc: gcp, length: len, cond: c }, () => thermo.longDnaTm(gcp, len, c)); }
    for (const s of seqs) { rec(f.misc, { fn: 'duplexDG', seq: s }, () => thermo.duplexDG(s)); rec(f.misc, { fn: 'clean', seq: s }, () => thermo.clean(s)); }
    for (const a of 'ACGT') for (const b of 'ACGT') rec(f.misc, { fn: 'stackDG', a, b }, () => thermo.stackDG(a, b));
    for (let i = 0; i < 30; i++) {
      const c = pick(conds), s = pick(seqs);
      const w = pick([undefined, {}, { tail: 4 }, { annealedLength: 12 }, { annealedLength: 100 }, { tail: 3, upperBound: true }, { annealedLength: 0 }]);
      rec(f.tmPrimer, { seq: s, where: w, cond: c }, () => thermo.tmPrimer(s, w, c));
      rec(f.tmOverlap, { seq: s, cond: c }, () => thermo.tmOverlap(s, c));
    }
    // annealing advice
    for (let i = 0; i < 80; i++) {
      const c = pick(conds), n = int(0, 3), list = [];
      for (let k = 0; k < n; k++) list.push({ tm: rnd() < 0.15 ? NaN : 45 + rnd() * 30, upperBound: rnd() < 0.3 });
      rec(f.annealing, { results: list, cond: c }, () => thermo.annealing(list, c));
    }
    rec(f.annealing, { results: [{ tm: 70, upperBound: false }], cond: { preset: 'generic-proofreading' } }, () => thermo.annealing([{ tm: 70, upperBound: false }], { preset: 'generic-proofreading' }));
    out('thermo', f);
  }

  // ───────────────────────── fold ─────────────────────────
  {
    const f = { hairpin: [], dimer: [], threePrime: [], loopPenalty: [] };
    const seqs = ['', 'A', 'ACGT', 'GGGGAAAACCCC', 'GGGCGCAAAAGCGCCC', 'ACACACACACACACAC', 'GAATTCGAATTC', 'AAAAAAAAAAAAAAAA', 'GGGGGGGGGGACGTCGAC', 'TTTTTTGTCGACGTCC', 'gtaaaacgacggccagt', 'ACG TAC GTA CG', 'ACGTNNACGT'];
    for (let i = 0; i < 70; i++) {
      if (i % 3 === 0) { const stem = randSeq(int(3, 9)), loop = randSeq(int(3, 14)); seqs.push(randSeq(int(0, 6)) + stem + loop + rc(stem) + randSeq(int(0, 6))); }
      else if (i % 3 === 1) { const stem = randSeq(int(4, 8)); seqs.push(mutate(stem + randSeq(int(3, 8)) + rc(stem), int(1, 2))); }
      else seqs.push(randSeq(int(2, 50)));
    }
    const p3 = JSON.parse(fs.readFileSync(path.join(root, 'test', 'fixtures', 'primer3-structure.json'), 'utf8'));
    for (const c of p3) seqs.push(c.seq);
    for (const s of seqs) { rec(f.hairpin, s, () => fold.hairpin(s)); rec(f.dimer, { a: s, b: s }, () => fold.dimer(s, s)); rec(f.threePrime, { seq: s }, () => fold.threePrimeStability(s)); }
    for (const n of [undefined, 3, 4, 6, 10, 0, 100]) for (const s of seqs.slice(0, 14)) rec(f.threePrime, { seq: s, n }, () => fold.threePrimeStability(s, n));
    for (let i = 0; i < 100; i++) {
      const a = pick(seqs); let b = pick(seqs);
      if (i % 2 === 0 && a.length > 8) { const p = int(0, a.length - 6); b = randSeq(int(0, 5)) + rc(a.slice(p, p + int(5, Math.min(14, a.length - p)))) + randSeq(int(0, 5)); }
      rec(f.dimer, { a, b }, () => fold.dimer(a, b));
    }
    for (let l = 0; l < 45; l++) rec(f.loopPenalty, l, () => fold.loopPenalty(l));
    out('fold', f);
  }

  // ───────────────────────── primers ─────────────────────────
  {
    const f = { describe: [], dnaFacts: [], wallace: [], gcPercent: [], runs: [], conditions: [], tm: [], estimates: [] };
    const conds = [null, { mono: 20, mg: 3, dntp: 1, conc: 1000 }, { saltModel: 'sl98-vonahsen' }, { mono: 100, mg: 0, dntp: 0, conc: 250 }, { mono: 'bad' }, { preset: 'generic-proofreading' }];
    const prim = ['GTAAAACGACGGCCAGT', 'AAAAAATTTTTTAAAAAA', 'ACGTACGTAACGATATATAT', 'ACGTACGTACGGGGCC', 'ACGTAC', 'GCGCGCGCGCGCGCGCGCGC', 'GAATTCGAATTC', '', 'ACGTNACGTACGT', ' gtaa aacg acgg ccagt ', 'ATATATATATATATATAT', 'GGGGGCCCCCGGGGGCCCCC', 'AGCTAGCTAGCTAGCTAGCTA'];
    for (let i = 0; i < 160; i++) prim.push(i % 4 === 0 ? mutate(pick(prim.slice(0, 5)), 2) : randSeq(int(8, 45), i % 7 === 0 ? 'GC' : 'ACGT'));
    for (const s of prim) { const c = pick(conds); rec(f.describe, { seq: s, cond: c }, () => primers.describe(s, c)); rec(f.estimates, { seq: s }, () => [primers.hairpinEstimate(s), primers.dimerEstimate(s, s)]); }
    for (const s of prim) { rec(f.wallace, s, () => primers.wallace(s)); rec(f.gcPercent, s, () => primers.gcPercent(s)); rec(f.runs, s, () => [primers.longestRun(s), primers.longestDinucRepeat(s)]); }
    for (let i = 0; i < 70; i++) { const s = pick(prim), c = pick(conds); rec(f.tm, { seq: s, cond: c }, () => primers.tm(s, c)); }
    for (const c of [undefined, null, {}, { mono: 10 }, { mono: 10, extra: 1 }, { conc: 1 }]) rec(f.conditions, c === undefined ? null : c, () => primers.conditions(c));
    const texts = ['', 'ACGTACGT', 'ACGTACG', 'acgtacgtacgt', 'ACGT ACGT 123', 'ACGTNNACGT', 'ACGUACGU', randSeq(8), randSeq(60), randSeq(61), randSeq(62), randSeq(119), randSeq(120), randSeq(121), randSeq(500), randSeq(2000, 'GC'), randSeq(300, 'AT')];
    for (let i = 0; i < 25; i++) texts.push(randSeq(int(0, 200), 'ACGTN'));
    for (const t of texts) for (const c of [null, { mono: 100, mg: 0, dntp: 0, conc: 250 }, { mono: 'x' }]) rec(f.dnaFacts, { text: t, cond: c }, () => primers.dnaFacts(t, c));
    out('primers', f);
  }

  // ───────────────────────── primeralign ─────────────────────────
  {
    const f = { align: [] };
    f.align.push({ in: { primer: '', template: '' }, out: align.align('', '') });
    f.align.push({ in: { primer: 'ACGT', template: '' }, out: align.align('ACGT', '') });
    f.align.push({ in: { primer: '', template: 'ACGT' }, out: align.align('', 'ACGT') });
    for (let i = 0; i < 60; i++) {
      const t = randSeq(int(8, 40));
      let p = t.slice(int(0, 6));
      if (i % 3 === 0) p = mutate(p, int(1, 3));
      if (i % 4 === 0) p = indel(p);
      if (i % 5 === 0) p = randSeq(int(3, 12)) + p;
      if (i % 7 === 0) p = p + randSeq(int(1, 4));
      if (i % 11 === 0) p = p.toLowerCase();
      if (i % 13 === 0) p = p.slice(0, 3) + 'N' + p.slice(4);
      const tpl = i % 17 === 0 ? t.slice(0, int(0, t.length)).toLowerCase() : t;
      rec(f.align, { primer: p, template: tpl }, () => align.align(p, tpl));
    }
    out('align', f);
  }

  // ───────────────────────── pcr ─────────────────────────
  const docs = [];
  for (let i = 0; i < 6; i++) docs.push({ seq: randSeq(int(150, 700)), circular: i % 2 === 0 });
  for (const g of golden.slice(0, 4)) docs.push({ seq: g.seq.slice(0, 1800), circular: !!g.circular });
  const sample = (d, r = rng) => {
    const n = d.seq.length, L = r.int(14, 30), at = r.int(0, Math.max(0, n - L));
    let p = d.seq.slice(at, at + L);
    if (r.rnd() < 0.5) p = rc(p);
    return p;
  };
  {
    const f = { bindingSites: [], pcr: [], penalty: [], designPair: [], designMutagenesis: [], productDoc: [], take: [], cleanPrimer: [] };
    const conds = [null, { mono: 20, mg: 3, dntp: 1, conc: 1000 }, { saltModel: 'sl98-vonahsen' }];
    // binding sites: exact, tailed, mismatched, gapped
    for (let i = 0; i < 50; i++) {
      const d = pick(docs), n = d.seq.length;
      let p = sample(d);
      if (i % 3 === 0) p = randSeq(int(3, 12)) + p;
      if (i % 5 === 0) p = mutate(p, 1);
      if (i % 7 === 0) p = indel(p);
      if (i % 11 === 0) p = p.slice(0, 5) + 'N' + p.slice(6);
      if (i % 13 === 0) p = p.toLowerCase();
      const o = { minExact: pick([undefined, 8, 12, 14, 20]), gapped: i % 2 === 0 ? true : undefined, conditions: pick(conds) };
      if (o.conditions === null) delete o.conditions;
      if (o.minExact === undefined) delete o.minExact;   // an explicit undefined would override the default 12 in JS and cannot be written in JSON
      // sites over the origin of a circular molecule: use a primer that spans it
      let seq = d.seq;
      if (d.circular && i % 9 === 0) { const q = Math.min(n - 1, int(5, 12)); p = d.seq.slice(n - q) + d.seq.slice(0, 18 - q); if (i % 18 === 0) p = rc(p); }
      rec(f.bindingSites, { seq, circular: d.circular, primer: p, opts: o }, () => pcr.bindingSites({ seq, circular: d.circular }, p, o));
    }
    // heavy gapped cases: insertions and deletions in a longer primer
    for (let i = 0; i < 20; i++) {
      const d = pick(docs);
      let p = d.seq.slice(int(0, Math.max(0, d.seq.length - 40)), 0) || sample(d, rng);
      const base = sample({ seq: d.seq }, rng) + randSeq(int(0, 4)); p = indel(mutate(base, i % 3), rng);
      const o = { minExact: pick([8, 12]), gapped: true };
      rec(f.bindingSites, { seq: d.seq, circular: d.circular, primer: p, opts: o }, () => pcr.bindingSites({ seq: d.seq, circular: d.circular }, p, o));
    }
    // edge cases
    for (const [seq, circ, p] of [['', false, 'ACGTACGTACGTACGT'], ['ACGTACGTACGTACGT', true, 'ACGTACGTACGTACGT'], ['ACGTACGTACGTACGT', false, 'ACGT'], ['AAAAAAAAAAAAAAAAAAAAAAAA', true, 'AAAAAAAAAAAAAAAA'], ['ACGT', true, 'ACGTACGTACGTACGTACGT'], ['ACGTRYACGTNNACGTAC', false, 'ACGTACGTACGT']]) {
      rec(f.bindingSites, { seq, circular: circ, primer: p, opts: {} }, () => pcr.bindingSites({ seq, circular: circ }, p, {}));
      rec(f.bindingSites, { seq, circular: circ, primer: p, opts: { minExact: 4, gapped: true } }, () => pcr.bindingSites({ seq, circular: circ }, p, { minExact: 4, gapped: true }));
    }
    // PCR products
    for (let i = 0; i < 30; i++) {
      const d = pick(docs), n = d.seq.length;
      const a = int(0, Math.max(0, n - 60)), b = Math.min(n, a + int(60, 500));
      const L = int(18, 26);
      let fw = d.seq.slice(a, a + L), rv = rc(d.seq.slice(Math.max(0, b - L), b));
      if (i % 3 === 0) fw = 'GGATCC' + fw;
      if (i % 4 === 0) rv = 'GAATTC' + rv;
      if (i % 9 === 0) rv = mutate(rv, 1);
      const pl = [{ name: 'F', seq: fw }, { name: 'R', seq: rv }];
      if (i % 5 === 0) pl.push({ name: 'F2', seq: sample(d) });
      if (i % 8 === 0) pl.push({ seq: sample(d) });
      const o = { minExact: pick([undefined, 10, 14]), maxProduct: pick([undefined, 100, 20000]), conditions: pick(conds) };
      if (o.conditions === null) delete o.conditions;
      for (const k of ['minExact', 'maxProduct']) if (o[k] === undefined) delete o[k];   // explicit undefined would override the defaults in JS and cannot be written in JSON
      rec(f.pcr, { seq: d.seq, circular: d.circular, primers: pl, opts: o }, () => pcr.pcr({ seq: d.seq, circular: d.circular }, pl, o));
    }
    // a circular product across the origin
    {
      const d = { seq: randSeq(300), circular: true }, n = 300;
      const fw = d.seq.slice(n - 12) + d.seq.slice(0, 8), rv = rc(d.seq.slice(40, 62));
      const pl = [{ name: 'F', seq: fw }, { name: 'R', seq: rv }];
      rec(f.pcr, { seq: d.seq, circular: true, primers: pl, opts: {} }, () => pcr.pcr(d, pl, {}));
      rec(f.pcr, { seq: d.seq, circular: false, primers: pl, opts: {} }, () => pcr.pcr({ seq: d.seq, circular: false }, pl, {}));
    }
    // product documents with features
    const featDocs = [];
    for (const g of golden) if (g.features && g.features.length) featDocs.push(g);
    const mkFeats = (n, circ, names) => {
      const feats = [];
      for (let k = 0; k < int(3, 9); k++) {
        const kind = int(0, 5), a = int(0, n - 2), b = int(a + 1, Math.min(n, a + int(5, 120))), strand = pick([1, -1, 0]);
        let locations;
        if (kind === 0) locations = [{ from: a, to: b, strand }];
        else if (kind === 1 && circ) locations = [{ from: b, to: a, strand }];
        else if (kind === 2) locations = [{ from: a, to: a, strand, site: true }];
        else if (kind === 3) locations = [{ from: a, to: Math.min(n, a + 10), strand }, { from: Math.min(n - 1, a + 30), to: Math.min(n, a + 50), strand }];
        else if (kind === 4) locations = [{ from: a, to: b, strand, openFrom: true, fromMax: Math.min(b, a + 3) }];
        else locations = [{ from: a, to: b, strand, openTo: true, toMin: Math.max(a, b - 2), pick: true }];
        const f = { type: pick(['CDS', 'gene', 'misc_feature', 'primer_bind']), name: 'feat' + k, strand, locations, qualifiers: { label: ['feat' + k], note: k % 2 ? ['a note'] : [] }, id: 100 + k };
        if (k % 3 === 0) { f.locOp = 'join'; f.qOrder = ['label', 'note']; f.remote = null; }
        if (f.type === 'primer_bind' && names && k % 2 === 0) f.name = names[k % names.length];
        feats.push(f);
      }
      return feats;
    };
    for (let i = 0; i < 20; i++) {
      const g = i % 2 === 0 && featDocs.length ? pick(featDocs) : null;
      const d = g ? { seq: g.seq, circular: !!g.circular, features: g.features, name: g.name } : (() => { const x = pick(docs); return { seq: x.seq, circular: x.circular, name: 'doc' + i, features: mkFeats(x.seq.length, x.circular, ['F', 'R']) }; })();
      const n = d.seq.length, a = int(0, Math.max(0, n - 120)), b = Math.min(n, a + int(80, 400)), L = int(18, 24);
      const pl = [{ name: 'F', seq: (i % 3 === 0 ? 'ACGT' : '') + d.seq.slice(a, a + L) }, { name: 'R', seq: rc(d.seq.slice(b - L, b)) }];
      const prods = pcr.pcr(d, pl, {});
      if (!prods.length) continue;
      const which = int(0, prods.length - 1), nm = i % 4 === 0 ? 'custom name' : undefined;
      const input = { doc: { seq: d.seq, circular: d.circular, name: d.name, features: d.features }, primers: pl, which, name: nm };
      rec(f.productDoc, input, () => pcr.productDoc(d, prods[which], nm));
    }
    {
      // a feature without qualifiers makes the JS throw
      const d = { seq: randSeq(200), circular: false, name: 'q', features: [{ type: 'gene', name: 'g', locations: [{ from: 10, to: 50, strand: 1 }] }] };
      const pl = [{ name: 'F', seq: d.seq.slice(5, 25) }, { name: 'R', seq: rc(d.seq.slice(100, 120)) }];
      const prods = pcr.pcr(d, pl, {});
      rec(f.productDoc, { doc: d, primers: pl, which: 0 }, () => pcr.productDoc(d, prods[0]));
      const d2 = { seq: d.seq, circular: false, name: 'q2', features: [{ type: 'gene', locations: [{ from: 10, to: 50, strand: 1 }], qualifiers: null }] };
      rec(f.productDoc, { doc: d2, primers: pl, which: 0 }, () => pcr.productDoc(d2, prods[0]));
    }
    // penalty of one candidate
    for (let i = 0; i < 45; i++) {
      const b = i % 5 === 0 ? 'AAAAATTTTTGGGGG' + randSeq(5) : randSeq(int(15, 32), i % 7 === 0 ? 'GC' : 'ACGT'), c = pick(conds), tt = pick([55, 60, 65]), sc = int(0, 3);
      const o = { targetTm: tt, conditions: c }; if (c === null) delete o.conditions;
      rec(f.penalty, { binding: b, opts: o, siteCount: sc }, () => pcr.primerPenalty(b, o, sc));
    }
    // designPair
    for (let i = 0; i < 12; i++) {
      const d = i < 3 ? { seq: randSeq(900), circular: false } : { seq: randSeq(int(400, 1500)), circular: false };
      const n = d.seq.length, a = int(100, n - 250), region = { from: a, to: a + int(30, 200) };
      const o = i === 0 ? {} : { targetTm: pick([58, 60, 62]), minLen: pick([18, 20]), maxLen: pick([24, 28]), slide: pick([10, 25, 40]), maxTmDiff: pick([2, 3]), top: pick([3, 5]), fwdTail: pick(['', 'GGATCC']), revTail: pick(['', 'gaattc']), conditions: pick(conds) };
      if (o.conditions === null) delete o.conditions;
      rec(f.designPair, { seq: d.seq, region, opts: o }, () => pcr.designPair({ seq: d.seq, circular: false }, region, o));
    }
    for (const [seq, region] of [[randSeq(100), { from: -1, to: 10 }], [randSeq(100), { from: 10, to: 200 }], [randSeq(100), { from: 10, to: 10 }], [randSeq(60) + 'N'.repeat(30) + randSeq(60), { from: 70, to: 100 }]]) {
      rec(f.designPair, { seq, region, opts: { slide: 5 } }, () => pcr.designPair({ seq, circular: false }, region, { slide: 5 }));
    }
    // mutagenesis primers (the older design in pcr.js)
    for (let i = 0; i < 30; i++) {
      const d = i % 10 === 9 ? { seq: randSeq(300), circular: false } : { seq: randSeq(int(200, 900)), circular: true }, n = d.seq.length;
      const from = int(0, n - 5), to = Math.min(n, from + int(0, 12)), rep = pick(['', 'GGG', 'ACGTACGTACGT', 'n', 'gc', randSeq(int(0, 20)), randSeq(40)]);
      const o = { mode: pick(['back-to-back', 'overlap', undefined]), targetTm: pick([undefined, 55, 62]), minLen: pick([undefined, 15, 20]), maxLen: pick([undefined, 30, 35]), conditions: pick(conds) };
      for (const k of Object.keys(o)) if (o[k] === undefined || (k === 'conditions' && o[k] === null)) delete o[k];   // explicit undefined would override defaults in JS; JSON cannot hold it
      const ch = { from, to, replacement: rep };
      rec(f.designMutagenesis, { seq: d.seq, circular: d.circular, change: ch, opts: o }, () => pcr.designMutagenesis(d, ch, o));
    }
    for (const [seq, ch] of [[randSeq(100), { from: 50, to: 40, replacement: 'A' }], [randSeq(100), { from: 50, to: 200, replacement: 'A' }], [randSeq(100), { from: -1, to: 3, replacement: 'A' }], ['', { from: 0, to: 0, replacement: 'ACG' }]]) {
      rec(f.designMutagenesis, { seq, circular: true, change: ch, opts: {} }, () => pcr.designMutagenesis({ seq, circular: true }, ch, {}));
    }
    // take
    for (let i = 0; i < 30; i++) {
      const s = randSeq(int(0, 30)), from = int(-5, 40), len = int(0, 45), circ = i % 2 === 0;
      rec(f.take, { seq: s, from, len, circular: circ }, () => pcr.take(s, from, len, circ));
    }
    for (const s of ['acgt', 'ACGTX n', 'xyz', 'AC-GT', '', 'ryn bdh', 'ACGUACGU']) rec(f.cleanPrimer, s, () => pcr.cleanPrimer(s));
    out('pcr', f);
  }

  // ───────────────────────── primerdesign ─────────────────────────
  {
    const f = { designPrimers: [] };
    const cases = [];
    const tmpl = n => randSeq(n);
    for (let i = 0; i < 16; i++) {
      const t = tmpl(int(500, 1400)), n = t.length, a = int(150, n - 350), target = { from: a, to: a + int(30, 150) };
      const o = { target };
      if (i % 2) Object.assign(o, { product: { min: pick([80, 150, 300]), max: pick([400, 600, 900]) }, len: { min: pick([18, 20]), max: pick([24, 26]) }, tm: { min: 56, opt: pick([58, 60]), max: 64 }, gc: { min: 35, max: 65 }, clamp: { min: pick([0, 1]), max: pick([3, 5]) } });
      if (i % 3 === 0) o.masks = [{ from: target.from - 60, to: target.from - 30 }, { from: target.to + 40, to: target.to + 60 }];
      if (i % 4 === 0) o.variants = [target.from - 20, { from: target.to + 30, to: target.to + 33 }, { from: 5 }];
      if (i % 4 === 1) { o.variants = [target.from - 20, target.to + 25]; o.variantAvoid = 'anywhere'; }
      if (i % 4 === 2) { o.variants = [target.from - 3]; o.variantEnd3 = 8; }
      if (i % 5 === 0) { o.maxTmDiff = 1.5; o.maxRun = 3; o.top = 3; o.shortlist = 15; }
      if (i % 6 === 0) o.conditions = { mono: 20, mg: 3, dntp: 1, conc: 1000 };
      let template = t;
      if (i % 5 === 3) { o.softMask = true; template = t.slice(0, target.from - 50).toUpperCase() + t.slice(target.from - 50, target.from - 20).toLowerCase() + t.slice(target.from - 20, target.to + 70).toUpperCase() + t.slice(target.to + 70, target.to + 100).toLowerCase() + t.slice(target.to + 100); }
      cases.push({ template, opts: o });
    }
    const T = tmpl(800);
    cases.push({ template: T, opts: {} }, { template: T, opts: { target: { from: -1, to: 5 } } }, { template: T, opts: { target: { from: 10, to: 900 } } }, { template: T, opts: { target: { from: 300, to: 300 } } },
      { template: T, opts: { target: { from: 300, to: 400 }, product: { max: 50 } } },
      { template: T, opts: { target: { from: 300, to: 400 }, tm: { min: 90, max: 95 } } },
      { template: T, opts: { target: { from: 300, to: 400 }, masks: [{ from: 0, to: 800 }] } },
      { template: T, opts: { target: { from: 300, to: 400 }, product: { min: 5000, max: 6000 } } },
      { template: 'ACGT'.repeat(60) + 'NNNN' + 'ACGT'.repeat(60), opts: { target: { from: 100, to: 150 } } },
      { template: T, opts: { target: { from: 300, to: 400 }, maxTmDiff: 0.01, top: 2 } });
    for (const c of cases) rec(f.designPrimers, c, () => design.designPrimers(c.template, c.opts));
    out('design', f);
  }

  // ───────────────────────── primerspec ─────────────────────────
  {
    const f = { buildIndex: [], check: [], weight: [] };
    const targets = [];
    for (let i = 0; i < 6; i++) targets.push({ name: 't' + i, seq: randSeq(int(100, 900)), circular: i % 2 === 0 });
    targets.push({ name: 'rep', seq: ('ACGTTGCA'.repeat(12) + randSeq(30)).repeat(3), circular: false });
    targets.push({ name: 'withN', seq: randSeq(80) + 'NNNN' + randSeq(80), circular: true });
    targets.push({ name: ' sp ace', seq: 'acgt acgt\nTTGA ' + randSeq(100), circular: false });
    const tlist = ts => ts.map(t => ({ name: t.name, seq: t.seq, circular: t.circular }));
    for (const k of [undefined, 4, 6, 8, 10, 12, 3, 13, 0]) {
      const ts = tlist(targets.slice(0, 3));
      rec(f.buildIndex, { targets: ts, k }, () => {
        const ix = spec.buildIndex(ts, k === undefined ? undefined : { k });
        return { k: ix.k, bases: ix.bases, targets: ix.targets.map(t => ({ name: t.name, length: t.length, circular: t.circular, seq: t.seq, table: [...t.table.entries()].sort((a, b) => a[0] - b[0]) })) };
      });
    }
    for (const t of [targets[6], targets[7], targets[8], { name: 'e', seq: '', circular: true }]) {
      rec(f.buildIndex, { targets: [t], k: 8 }, () => {
        const ix = spec.buildIndex([t], { k: 8 });
        return { k: ix.k, bases: ix.bases, targets: ix.targets.map(x => ({ name: x.name, length: x.length, circular: x.circular, seq: x.seq, table: [...x.table.entries()].sort((a, b) => a[0] - b[0]) })) };
      });
    }
    const ps = t => { const L = int(18, 28), at = int(0, Math.max(0, t.seq.length - L)); let p = t.seq.slice(at, at + L); return rnd() < 0.5 ? rc(p) : p; };
    for (let i = 0; i < 20; i++) {
      const ts = tlist(pick([targets.slice(0, 2), targets.slice(0, 5), [targets[6]], [targets[7], targets[0]], [targets[8], targets[1]], targets.slice(0, 1)]));
      const pl = [];
      for (let k = 0; k < int(1, 3); k++) {
        let s = ps(pick(ts));
        if (k === 0 && i % 2) s = mutate(s, int(1, 3));
        if (i % 5 === 0) s = 'GGATCC' + s;
        const p = { name: pick(['F' + k, undefined, '']), seq: s };
        if (i % 5 === 0) p.tail = 6;
        if (i % 7 === 0) p.tail = pick([0, 2, 100]);
        pl.push(p);
      }
      if (i % 9 === 0) pl.push({ name: 'short', seq: 'ACGTACG' });
      if (i % 11 === 0) pl.push({ name: 'bad', seq: 'ACGTNACGTACGTACGTAC' });
      if (i % 13 === 0) pl.push({ name: 'empty', seq: '' });
      const o = pick([{}, { k: 6 }, { k: 10 }, { maxScore: 3 }, { maxScore: 20 }, { maxProduct: 300 }, { k: 12, maxScore: 12 }]);
      rec(f.check, { primers: pl, targets: ts, opts: o }, () => spec.check(pl, ts, o));
    }
    // F and R on the same target make a product
    for (let i = 0; i < 12; i++) {
      const t = targets[i % 2 === 0 ? 0 : 1], n = t.seq.length, a = int(0, n - 200), b = a + int(60, 190);
      const pl = [{ name: 'F', seq: t.seq.slice(a, a + 22) }, { name: 'R', seq: rc(t.seq.slice(b - 22, b)) }, { name: 'Fm', seq: mutate(t.seq.slice(a + 3, a + 25), 1) }];
      rec(f.check, { primers: pl, targets: tlist([t, targets[2]]), opts: {} }, () => spec.check(pl, tlist([t, targets[2]]), {}));
    }
    // errors and limits
    rec(f.check, { primers: [{ name: 'a', seq: 'ACGTACGTACGT' }], targets: [], opts: {} }, () => spec.check([{ name: 'a', seq: 'ACGTACGTACGT' }], [], {}));
    rec(f.check, { primers: [{ name: 'a', seq: 'ACGTACGTACGT' }], targets: [{ name: 'x', seq: '  ', circular: false }], opts: {} }, () => spec.check([{ name: 'a', seq: 'ACGTACGTACGT' }], [{ name: 'x', seq: '  ', circular: false }], {}));
    rec(f.check, { primers: [], targets: tlist(targets.slice(0, 1)), opts: {} }, () => spec.check([], tlist(targets.slice(0, 1)), {}));
    rec(f.check, { primers: [{ name: 'a', seq: 'ACGTACGTACGT' }], targets: tlist(targets.slice(0, 1)), opts: { k: 20 } }, () => spec.check([{ name: 'a', seq: 'ACGTACGTACGT' }], tlist(targets.slice(0, 1)), { k: 20 }));
    rec(f.check, { primers: [{ name: 'a', seq: 'ACGTACGTACGT' }], targets: tlist(targets.slice(0, 1)), opts: { k: 2 } }, () => spec.check([{ name: 'a', seq: 'ACGTACGTACGT' }], tlist(targets.slice(0, 1)), { k: 2 }));
    // a primer that binds in more than 200 places is capped
    {
      const rep = [{ name: 'poly', seq: 'ACACACACACACACACACAC'.repeat(1), circular: false }, { name: 'big', seq: 'AC'.repeat(2500), circular: false }];
      rec(f.check, { primers: [{ name: 'p', seq: 'ACACACACACACACACAC' }], targets: rep, opts: { maxScore: 30 } }, () => spec.check([{ name: 'p', seq: 'ACACACACACACACACAC' }], rep, { maxScore: 30 }));
    }
    for (let d = 0; d <= 14; d++) rec(f.weight, d, () => spec.mismatchWeight(d));
    out('spec', f);
  }

  // ───────────────────────── primerlist ─────────────────────────
  {
    const f = { noteSequence: [], primersOf: [], boundRange: [], primerFeature: [] };
    const toks = ['primer', 'Primer', 'PRIMER', 'sequence', 'Sequence', ' ', '  ', ':', '=', 'ACGT', 'acgt', 'ggcc', 'N', 'rykm', 'xyz', '\t', '\n', '1', 'primer sequence', 'primer  sequence', ',', 'ACG T', 'seq', 'sequence:', 'primer:', 'Z'];
    const notes = ['primer ACGT', 'Primer: acgt', 'primer sequence = ACGTN', 'SEQUENCE:  gg cc', 'primer', 'primer ', 'primer:', 'primer: ', 'sequence', 'primer sequence', 'primer sequenceACGT', 'primer xyz', 'primersACGT',
      '  primer   ACGT  ', 'primer\nACGT', 'ACGT', '', 'primer sequence: ', 'primer sequence ACGT', 'primer=', 'primer =', 'primer = ', 'Sequence = ggatcc', 'a note', 'primerACGT', 'primer acgtu', 'primer sequence sequence'];
    for (let i = 0; i < 260; i++) { let s = ''; for (let k = 0; k < int(1, 6); k++) s += pick(toks); notes.push(s); }
    for (const nt of notes) {
      const feat = { type: 'primer_bind', qualifiers: { note: [nt] } };
      rec(f.noteSequence, feat, () => plist.noteSequence(feat));
    }
    for (const q of [undefined, {}, { note: [] }, { note: ['x', 'primer ACGT'] }, { note: ['primer', 'primer GG'] }, { note: ['a', 'b'] }]) { const feat = { type: 'primer_bind', qualifiers: q }; rec(f.noteSequence, feat, () => plist.noteSequence(feat)); }
    rec(f.noteSequence, { type: 'primer_bind' }, () => plist.noteSequence({ type: 'primer_bind' }));
    // documents
    for (let i = 0; i < 30; i++) {
      const circ = i % 2 === 0, seq = randSeq(int(80, 400)), n = seq.length, feats = [], dp = [];
      for (let k = 0; k < int(1, 5); k++) {
        const L = int(15, 30), a = int(0, n - L), strand = pick([1, -1, 0, undefined]);
        const site = seq.slice(a, a + L);
        let locations = [{ from: a, to: a + L, strand: pick([1, -1]) }];
        if (k === 0 && circ && i % 4 === 0) locations = [{ from: n - 10, to: n }, { from: 0, to: 12 }];
        if (k === 1 && i % 5 === 0) locations = [{ from: a, to: a + 8 }, { from: a + 20, to: a + 30 }];
        if (k === 2 && circ) locations = [{ from: n - 6, to: 9, strand: -1 }];
        const full = strand === -1 ? rc(site) : site;
        const f0 = { type: 'primer_bind', id: k + 1, name: pick(['P' + k, 'Q' + k, '', undefined]), locations, qualifiers: { note: [pick(['primer ' + 'GGATCC' + full, 'primer ' + mutate(full, 1), 'unrelated', 'primer: ' + full.toLowerCase(), 'primer sequence ' + randSeq(8)])] } };
        if (strand !== undefined) f0.strand = strand;
        if (k === 3) f0.type = 'gene';
        feats.push(f0);
      }
      if (i % 3 === 0) dp.push({ name: 'P0', seq: 'ACGTACGT' }, { name: 'free', seq: 'GGATCCGATC', binding: [] }, { name: 'bound', seq: 'AAAA', binding: [1, 2] }, { name: 'b2', seq: 'CCCC', binding: 'x' }, { name: 'free2', seq: 'TTTTT' });
      const doc = { seq, circular: circ, features: feats };
      if (dp.length) doc.primers = dp;
      rec(f.primersOf, doc, () => plist.primersOf(doc));
      feats.forEach((ft, idx) => rec(f.boundRange, { doc, index: idx }, () => plist.boundRange(doc, ft)));
    }
    rec(f.boundRange, { doc: { seq: 'ACGT', features: [] }, index: -1 }, () => plist.boundRange({ seq: 'ACGT', features: [] }, null));
    rec(f.boundRange, { doc: { seq: 'ACGT', features: [{ type: 'gene', locations: [{ from: 0, to: 2 }] }] }, index: 0 }, () => plist.boundRange({ seq: 'ACGT' }, { type: 'gene', locations: [{ from: 0, to: 2 }] }));
    rec(f.boundRange, { doc: { seq: 'ACGT', features: [{ type: 'primer_bind', locations: [] }] }, index: 0 }, () => plist.boundRange({ seq: 'ACGT' }, { type: 'primer_bind', locations: [] }));
    for (let i = 0; i < 20; i++) {
      const name = pick(['P', 'fwd 1', '']), seq = pick(['ggatccACGT', 'acgt xyz', '', 'ACGTN']), site = { from: int(0, 50), to: int(51, 90), strand: pick([1, -1]) };
      rec(f.primerFeature, { name, seq, site }, () => plist.primerFeature(name, seq, site));
    }
    out('list', f);
  }

  // ───────────────────────── degenerate ─────────────────────────
  {
    const f = { expandCodon: [], analyse: [], clones: [], multiSite: [], findCodon: [], expandPrimer: [], mixtureFreq: [] };
    const codons = ['NNK', 'nnk', 'ATG', 'TGG', 'NDT', 'VHG', 'VMA', 'NNN', 'RYN', 'AAA', 'TAA', 'abc', 'NN', 'NNKK', '', 'ACGT', 'bdh', 'ßAC', ' NN', 'NN\n', 'BBB', 'WWW'];
    for (const c of codons) rec(f.expandCodon, c, () => deg.expandCodon(c));
    const names = [...Object.keys(deg.SCHEMES), 'nnk', '22C', 'ndt', 'NNK ', 'ATG', 'constructor-ish', 'RRR', 'XYZ', 'NNNN', '', 'small-Intelligent'];
    for (const c of names) rec(f.analyse, c, () => deg.analyse(c));
    for (const c of codons) rec(f.analyse, c, () => deg.analyse(c));
    for (const parts of [[['NNK', 1]], [['NDT', 12], ['VHG', 9], ['TGG', 1]], [['ATG', 1], ['TGG', 3]], [['AAA', 0.5], ['AAG', 0.25], ['TAA', 0.25]], [], [['XX', 1]], [['NNN', 0]]]) rec(f.mixtureFreq, parts, () => deg.mixtureFreq(parts));
    for (const N of [0, 1, 2, 3, 20, 32, 64, 100, 1000, 12 * 12 * 12, 1e6, 5e9, NaN, 0.5]) for (const P of [0.5, 0.95, 0.99, 0, 1, -1, 0.9999999]) {
      rec(f.clones, { fn: 'coverage', N: Number.isNaN(N) ? null : N, P }, () => deg.clonesForCoverage(N, P));
      rec(f.clones, { fn: 'variant', N: Number.isNaN(N) ? null : N, P }, () => deg.clonesForVariant(N < 1 ? N : 1 / (N || 1), P));
    }
    for (let i = 0; i < 40; i++) {
      const fr = Array.from({ length: int(1, 20) }, () => rnd() * 0.2 + 0.001), T = pick([1, 5, 10, 50, 100, 1000, 10000]);
      rec(f.clones, { fn: 'expected', freqs: fr, T }, () => deg.expectedCoverage(fr, T));
      { const PP = pick([0.5, 0.9, 0.95, 0.99]); rec(f.clones, { fn: 'all', freqs: fr, P: PP }, () => deg.clonesForAll(fr, PP)); }
      const P = pick([0.5, 0.9, 0.95, 0.99]);
      rec(f.clones, { fn: 'all', freqs: fr, P }, () => deg.clonesForAll(fr, P));
    }
    rec(f.clones, { fn: 'expected', freqs: [], T: 5 }, () => deg.expectedCoverage([], 5));
    rec(f.clones, { fn: 'all', freqs: [], P: 0.9 }, () => deg.clonesForAll([], 0.9));
    rec(f.clones, { fn: 'all', freqs: [1e-15], P: 0.9 }, () => deg.clonesForAll([1e-15], 0.9));
    rec(f.clones, { fn: 'all', freqs: [0.1, 0.2], P: 1.5 }, () => deg.clonesForAll([0.1, 0.2], 1.5));
    for (const sch of [['NNK'], ['NNK', 'NNK', 'NNK'], ['NDT', '22c'], ['22c', '22c'], ['small-intelligent'], ['NNN', 'NNS', 'DBK'], [], ['XYZ'], ['ATG', 'TGG'], ['NNK', 'NNK', 'NNK', 'NNK', 'NNK']]) for (const o of [undefined, { coverage: 0.99 }, { coverage: 0.5 }, { coverage: 0 }]) rec(f.multiSite, { schemes: sch, opts: o }, () => deg.multiSite(sch, o));
    for (const o of [{ want: 'ACD' }, { want: 'LIVM' }, { want: 'FYW' }, { want: 'ST', maxExtra: 0 }, { want: 'ST', maxExtra: 2 }, { want: 'M' }, { want: 'W', allowStop: true }, { want: '*' }, { want: '' }, { want: 'xyz' }, { want: 'ACDEFGHIKLMNPQRSTVWY' }, { want: 'KR', allowStop: true, maxExtra: 1 }, { want: 'AG', maxExtra: null }, { want: 'agc' }, { want: 'DE' }, { want: 'ILV', maxExtra: 0 }]) rec(f.findCodon, o, () => deg.findCodon(o));
    for (const [s, lim] of [['ACGT', undefined], ['NNK', undefined], ['acgtn', undefined], ['NNNNN', undefined], ['NNNNNNNN', undefined], ['NNNNNN', undefined], ['', undefined], ['ACGX', undefined], ['A C', undefined], ['NNN', 8], ['NNN', 7], ['RY', 3], ['RY', 4], ['NNNN', 1e9], ['N'.repeat(20), 1e9], ['ACGTU', undefined], ['😀', undefined]]) rec(f.expandPrimer, { seq: s, limit: lim }, () => deg.expandPrimer(s, lim));
    out('degenerate', f);
  }

  // ───────────────────────── mutagenesis ─────────────────────────
  {
    const f = { normalise: [], apply: [], chooseMethod: [], design: [], saturation: [] };
    const changes = [
      { type: 'substitution', from: 10, to: 13, replacement: 'GGG' }, { type: 'substitution', from: 10, to: 11, replacement: 'n' }, { type: 'substitution', from: 10, to: 10, replacement: 'GG' }, { type: 'substitution', from: 10, to: 20, replacement: '' },
      { from: 5, to: 8, replacement: 'acg' }, { from: 5, to: 8 }, { from: 5, to: 5, replacement: 'AC' }, { from: 5, to: 5 }, { from: 8, to: 5, replacement: 'A' }, { from: -1, to: 5, replacement: 'A' },
      { type: 'insertion', at: 7, insert: 'ACGTACGT' }, { type: 'insertion', at: 7, insert: '' }, { type: 'insertion', at: 7 }, { type: 'insertion', insert: 'AC' }, { type: 'insertion', at: 0, insert: 'A'.repeat(20) }, { type: 'insertion', at: 7, insert: 'ACGT'.repeat(10) }, { type: 'insertion', at: 7, insert: 'ACGT'.repeat(40) },
      { type: 'deletion', from: 3, to: 9 }, { type: 'deletion', from: 3, to: 3 }, { type: 'deletion', from: 3, to: 150 }, { type: 'deletion', from: 3, to: 12 }, { type: 'foo', from: 3, to: 6, replacement: 'A' }, { type: 'substitution', from: 10, to: 40, replacement: 'A'.repeat(25) },
      { type: 'substitution', from: 10, to: 13, replacement: 'NNK' }, { type: 'substitution', from: 10, to: 13, replacement: 'gg-g x' }, {}, { type: 'substitution' }
    ];
    for (const c of changes) for (const n of [undefined, 100, 12, 0, 300]) rec(f.normalise, { change: c, n: n === undefined ? null : n }, () => mut.normalise(c, n === undefined ? undefined : n));
    for (const c of changes) rec(f.apply, { seq: 'ACGTACGTACGTACGTACGTACGTACGTACGT', change: c }, () => mut.apply('ACGTACGTACGTACGTACGTACGTACGTACGT', c));
    for (const c of changes) for (const t of [undefined, { circular: true }, { circular: false }, { length: 5 }]) rec(f.chooseMethod, { change: c, template: t === undefined ? null : t }, () => mut.chooseMethod(c, t));
    const cons = [null, { mono: 20, mg: 3, dntp: 1, conc: 1000 }];
    for (let i = 0; i < 55; i++) {
      const circ = i % 6 !== 5, seq = randSeq(int(120, 700)), n = seq.length, from = int(20, n - 60), c = pick([
        { type: 'substitution', from, to: from + int(1, 6), replacement: randSeq(int(1, 6)) }, { type: 'substitution', from, to: from + 3, replacement: 'NNK' }, { type: 'substitution', from, to: from + 1, replacement: 'G' },
        { type: 'deletion', from, to: from + int(1, 30) }, { type: 'insertion', at: from, insert: randSeq(int(1, 12)) }, { type: 'insertion', at: from, insert: randSeq(int(15, 50)) }, { type: 'insertion', at: from, insert: randSeq(int(60, 130)) },
        { type: 'substitution', from, to: from + int(10, 40), replacement: randSeq(int(10, 40)) }]);
      const o = { method: pick([undefined, undefined, 'overlapping', 'back-to-back', 'inverse', 'single-primer', 'bogus', '']), targetTm: pick([undefined, 55, 62]), minLen: pick([undefined, 15, 22]), maxLen: pick([undefined, 30, 40]), tailMax: pick([undefined, 10, 30]), circularise: pick([undefined, 'ligation', 'overlap', 'other']), conditions: pick(cons) };
      for (const k of Object.keys(o)) if (o[k] === undefined || (k === 'conditions' && o[k] === null)) delete o[k];
      rec(f.design, { seq, circular: circ, change: c, opts: o }, () => mut.design({ seq, circular: circ }, c, o));
    }
    // near the ends of a linear template, degenerate bases, out of range
    for (const [seq, circ, c, o] of [[randSeq(60), false, { type: 'substitution', from: 2, to: 5, replacement: 'ggg' }, { method: 'overlapping' }], [randSeq(60), false, { type: 'deletion', from: 50, to: 58 }, { method: 'back-to-back' }],
      [randSeq(60), false, { type: 'substitution', from: 20, to: 23, replacement: 'NNK' }, { method: 'back-to-back' }], [randSeq(300), true, { type: 'substitution', from: 100, to: 103, replacement: 'NNN' }, { method: 'overlapping', minLen: 12 }],
      [randSeq(300), true, { type: 'substitution', from: 0, to: 3, replacement: 'AAA' }, { method: 'overlapping' }], [randSeq(300), true, { type: 'substitution', from: 297, to: 300, replacement: 'AAA' }, { method: 'back-to-back' }],
      [randSeq(100), true, { type: 'substitution', from: 90, to: 120, replacement: 'A' }, {}], ['', true, { type: 'insertion', at: 0, insert: 'ACGT' }, { method: 'back-to-back' }], [randSeq(300), true, { type: 'substitution', from: 100, to: 103, replacement: 'N'.repeat(40) }, { method: 'single-primer' }],
      [randSeq(300), true, { type: 'insertion', at: 100, insert: 'ACGT' }, {}], [randSeq(300), true, { type: 'deletion', from: 100, to: 130 }, {}]]) {
      rec(f.design, { seq, circular: circ, change: c, opts: o }, () => mut.design({ seq, circular: circ }, c, o));
    }
    // saturation
    for (let i = 0; i < 24; i++) {
      const strand = i % 3 === 0 ? -1 : (i % 3 === 1 ? 1 : undefined), len = 3 * int(20, 60), start = int(5, 50), seq = randSeq(start + len + 60);
      const cds = { from: start, to: start + len }; if (strand !== undefined) cds.strand = strand;
      const sp = { cds, codons: [1, int(2, len / 3 - 1), len / 3].slice(0, int(1, 3)), scheme: pick([undefined, 'NNK', '22c', 'small-intelligent', 'NDT', 'ATG', 'xyz']), method: pick([undefined, 'overlapping', 'back-to-back']) };
      if (i % 5 === 0) sp.options = { targetTm: 58, maxLen: 38 };
      if (i % 7 === 0) sp.options = { method: 'single-primer' };
      for (const k of Object.keys(sp)) if (sp[k] === undefined) delete sp[k];
      rec(f.saturation, { seq, circular: i % 4 !== 0, spec: sp }, () => mut.saturation({ seq, circular: i % 4 !== 0 }, sp));
    }
    {
      const seq = randSeq(300);
      for (const sp of [{ cds: { from: 0, to: 100 }, codons: [1] }, { cds: { from: 0, to: 301 }, codons: [1] }, { cds: { from: -3, to: 60 }, codons: [1] }, { cds: { from: 0, to: 60 }, codons: [21] }, { cds: { from: 0, to: 60 }, codons: [0] }, { cds: { from: 0, to: 60 }, codons: [] }, { cds: { from: 3, to: 60 }, codons: [1], scheme: 'NN' }])
        rec(f.saturation, { seq, circular: true, spec: sp }, () => mut.saturation({ seq, circular: true }, sp));
    }
    out('mut', f);
  }

  // ───────────────────────── overlapdesign ─────────────────────────
  {
    const f = { scoreOverlap: [], optimiseJunction: [], planAssembly: [], presetOf: [] };
    const ids = Object.keys(ov.PRESETS), cons = [null, { mono: 20, mg: 3, dntp: 1, conc: 1000 }, { strandModel: 'equimolar', overlapConc_nM: 200 }];
    for (let i = 0; i < 45; i++) {
      const O = i % 6 === 0 ? 'AAAAAGGGGGCCCCCTTTTT' : (i % 6 === 1 ? 'GAATTCGAATTC' : randSeq(int(10, 40), i % 7 === 0 ? 'GC' : 'ACGT')), pr = pick(ids), c = pick(cons);
      const others = i % 3 === 0 ? [randSeq(50) + O + randSeq(20)] : (i % 3 === 1 ? [randSeq(60), randSeq(60)] : undefined);
      const ctx = {}; if (c) ctx.conditions = c; if (others) ctx.others = others;
      rec(f.scoreOverlap, { O, preset: pr, ctx }, () => ov.scoreOverlap(O, ov.PRESETS[pr], ctx));
    }
    for (let i = 0; i < 30; i++) {
      const L = randSeq(int(10, 80)), Rr = randSeq(int(10, 80)), pr = i % 13 === 0 ? 'nope' : pick(ids);
      const o = { leftMode: pick([undefined, 'pcr', 'fixed']), rightMode: pick([undefined, 'pcr', 'fixed']), top: pick([undefined, 1, 5]), conditions: pick(cons) };
      if (i % 4 === 0) o.others = [L + Rr, randSeq(50)];
      for (const k of Object.keys(o)) if (o[k] === undefined || (k === 'conditions' && o[k] === null)) delete o[k];
      const l = i % 17 === 0 ? 'ACG' : (i % 19 === 0 ? 'ACGNACGTACGTACGTACGTAC' : L);
      rec(f.optimiseJunction, { left: l, right: Rr, preset: pr, opts: o }, () => ov.optimiseJunction(l, Rr, pr, o));
    }
    const custom = { minOverlap: 12, maxOverlap: 18, targetTm: 48 };
    rec(f.optimiseJunction, { left: randSeq(40), right: randSeq(40), preset: custom, opts: {} }, () => ov.optimiseJunction('ACGTTGCAAGCTTGGCATCGGATCCATGACGTACG', 'TTGACCATGGCATCGATGACTGACGATCAGTC', custom, {}));
    f.optimiseJunction[f.optimiseJunction.length - 1].in.left = 'ACGTTGCAAGCTTGGCATCGGATCCATGACGTACG'; f.optimiseJunction[f.optimiseJunction.length - 1].in.right = 'TTGACCATGGCATCGATGACTGACGATCAGTC';
    for (let i = 0; i < 26; i++) {
      const n = int(1, 5), pieces = [];
      for (let k = 0; k < n; k++) { const p = { seq: randSeq(int(50, 400)) }; if (k % 2 === 0 || i % 3 === 0) p.name = 'piece' + k; if (i % 4 === 1 && k === 0) p.mode = 'fixed'; else if (i % 5 === 1 && k === 1) p.mode = 'fixed'; else if (i % 3 === 2) p.mode = 'pcr'; pieces.push(p); }
      if (i % 7 === 0 && pieces.length > 1) { pieces[0].seq = pieces[0].seq.toLowerCase(); }
      const pr = i === 3 ? 'nope' : pick(ids), o = { linear: i % 3 === 0, conditions: pick(cons) };
      if (o.conditions === null) delete o.conditions;
      rec(f.planAssembly, { pieces, preset: pr, opts: o }, () => ov.planAssembly(pieces, pr, o));
    }
    {
      const pieces = [{ name: 'a', seq: randSeq(120), mode: 'fixed' }, { name: 'b', seq: randSeq(120), mode: 'fixed' }];
      rec(f.planAssembly, { pieces, preset: 'gibson', opts: {} }, () => ov.planAssembly(pieces, 'gibson', {}));
      const p2 = [{ name: 'a', seq: 'ACGT'.repeat(5), mode: 'pcr' }, { name: 'b', seq: 'ACGT'.repeat(5), mode: 'pcr' }];
      rec(f.planAssembly, { pieces: p2, preset: 'user', opts: {} }, () => ov.planAssembly(p2, 'user', {}));
      const p3 = [{ name: 'a', seq: randSeq(100) }, { name: 'b', seq: randSeq(100) }, { name: 'c', seq: randSeq(100) }];
      rec(f.planAssembly, { pieces: p3, preset: custom, opts: { linear: true } }, () => ov.planAssembly(p3, custom, { linear: true }));
    }
    for (const p of [...ids, 'nope', '']) rec(f.presetOf, p, () => ov.presetOf(p));
    out('overlap', f);
  }

  // ───────────────────────── calc ─────────────────────────
  {
    const f = { parse: [], quantity: [], convert: [], autoVolume: [], dilution: [], dsDna: [], wellArea: [], seeding: [], passage: [], growth: [] };
    const texts = ['5 mg/mL', '5mg/mL', '  5   mg/mL  ', '-1.5e-3 uM', '1e6 cells/mL', '.5 mL', '5. mL', '+5 mL', '5 µL', '5 μL', '5 uL', '55', '5', '5 ', '5e', '5e3', '5e+3 mL', '5e+ mL', '5.5.5 mL', 'abc', '', ' ', '5\nmL', '5 m\nL', '5 mL\n', '1e999 mL',
      '5 kg', '5 mg/uL', '5 mL/mg', '2 M', '2 mM', '3 h', '3 min', '3 d', '5 cells', '7 g/L', '7 mg/ml', '0x10 mL', '1_0 mL', 'Infinity mL', '5 mg / mL', '5 mg/mL/s', '5m', '5e5m', '5ee3 mL', '5E3 L', '5 pM', '5 nM', '5 fmol', '5 kmol', '5 kL', '5 pL', '5 ng/µL', '10 nmol/mL',
      '1e6cells/mL', '0 mL', '-0 mL', '12345678901234567890 uL', '0.000001 L', '5  mL', '5 mL', '1 s', '1 l', '1 ML', '1 Ml', '1e-5e3 mL', '00012 mL', '1.e3 mL', '.e3 mL', '- 5 mL', '5 +mL', '5 mol', '5 mmol', '5 kg/L', '5 g/mL', '5 pg/mL', '1e3 fmol/uL', '5 uM ', '5uM', '5 u M', '5 %'];
    for (const t of texts) rec(f.parse, t, () => calc.parse(t));
    for (const [v, u] of [[5, 'mL'], [0, 'uL'], [-3.5, 'mg/mL'], [1e6, 'cells/mL'], [5, 'bogus'], [5, ''], [5, ' mM '], [5, 'µM'], [5, 'ng/uL'], [1e21, 'L'], [1e-30, 'nmol']]) rec(f.quantity, { value: v, unit: u }, () => calc.quantity(v, u));
    const qs = ['5 mg/mL', '2 mM', '100 uL', '3 nmol', '10 ng', '1e6 cells/mL', '5 g/L', '0.5 mL', '2 h', '10 ng/uL', '1 M', '50 mol', '1 kg', 5, null, '', 'x', { dim: 'volume', base: 0.001, unit: 'mL', value: 1 }, { dim: 'mass', base: Infinity }, {}];
    const units = ['uL', 'mL', 'L', 'mg', 'ng', 'g', 'nmol', 'umol', 'mol', 'mM', 'uM', 'M', 'mg/mL', 'ng/uL', 'g/L', 'cells/mL', 'cells/L', 'min', 's', 'bogus', 'mg/mg', ''];
    for (let i = 0; i < 260; i++) { const q = pick(qs), u = pick(units), mw = pick([undefined, 0, -1, 330, 650, 58500, 1.5]); const o = mw === undefined ? undefined : { mw }; rec(f.convert, { q, unit: u, mw }, () => calc.convert(q, u, o)); }
    for (const l of [0, 1, 0.5, 0.0005, 4.9999e-4, 0.0000005, 4.99e-7, 1e-9, 1e-12, 2e-6, 0.00099, 7.5e-5, -1, -0.002, 12.5, 1e-15, 5e-4 * (1 - 1e-9)]) rec(f.autoVolume, l, () => calc.autoVolume(l));
    const dil = [];
    for (const c1 of ['10 mg/mL', '1 M', '5 mM', '100 ng/uL', '1e7 cells/mL', '2 g/L']) for (const c2 of ['1 mg/mL', '100 mM', '1 uM', '10 ng/uL', '1e5 cells/mL', '1 mg/mL', '0 mg/mL', '20 g/L']) dil.push({ c1, c2, v2: pick(['500 uL', '10 mL', '1 L', '5 uL', '2 mg']), mw: pick([undefined, 58500, 0]) });
    dil.push({ c1: '10 mg/mL', c2: '1 uL', v2: '1 mL' }, { c1: '1 M', c2: '1 mM', v2: '1 nL', minPipetteUl: 0.1 }, { c1: '1 M', c2: '1 mM', v2: '1 mL', minPipetteUl: 5 }, { c1: 5, c2: '1 mM', v2: '1 mL' }, { c1: '1 M', c2: '1 mM' }, { c1: '1 M', c2: '1 uM', v2: '1 mL', mw: 100 }, { c1: '1 mg/mL', c2: '1 mM', v2: '1 mL', mw: 100 }, { c1: '1e6 cells/mL', c2: '1 mM', v2: '1 mL', mw: 100 });
    for (const d of dil) rec(f.dilution, d, () => calc.dilution(d));
    for (const [ng, bp, o] of [[100, 3000, undefined], [50, 1, undefined], [0, 500, undefined], [100, 0, undefined], [100, -5, undefined], [100, 3000, { massPerBp: 660 }], [100, 3000, { massPerBp: 0 }], [1, 10, {}], [1e-3, 1e5, undefined]]) { rec(f.dsDna, { fn: 'pmol', ng, bp, o }, () => calc.dsDnaPmol(ng, bp, o)); rec(f.dsDna, { fn: 'ng', ng, bp, o }, () => calc.dsDnaNg(ng, bp, o)); }
    for (const d of [0, 1, 6, 35, 15.6, -1, 0.001, 100]) rec(f.wellArea, d, () => calc.wellArea(d));
    const seeds = [{ areaCm2: 9.6, densityPerCm2: 5e4, finalVolumeMl: 2, stock: 1e6 }, { areaCm2: 9.6, densityPerCm2: 5e4, finalVolumeMl: 2, stock: '1e6 cells/mL' }, { areaCm2: 9.6, densityPerCm2: 5e4, finalVolumeMl: 2, stock: '2 mM' },
      { areaCm2: 9.6, densityPerCm2: 5e4, finalVolumeMl: 2, stock: 1e6, viabilityPct: 90 }, { areaCm2: 9.6, densityPerCm2: 5e4, finalVolumeMl: 2, stock: 1e6, viabilityPct: 0 }, { areaCm2: 9.6, densityPerCm2: 5e4, finalVolumeMl: 2, stock: 1e6, viabilityPct: 101 },
      { areaCm2: 75, densityPerCm2: 1e5, finalVolumeMl: 1, stock: 1e5 }, { areaCm2: 75, densityPerCm2: 1e5, finalVolumeMl: 1, stock: 123456 }, { areaCm2: 0.1, densityPerCm2: 10, finalVolumeMl: 1, stock: 1e9 }, { areaCm2: 0, densityPerCm2: 10, finalVolumeMl: 1, stock: 1e9 },
      { areaCm2: 1, densityPerCm2: 10, finalVolumeMl: 0, stock: 1e9 }, { areaCm2: 1, densityPerCm2: 10, finalVolumeMl: 1, stock: 0 }, { areaCm2: 1, densityPerCm2: 10, finalVolumeMl: 1, stock: -5 }, { areaCm2: 1, densityPerCm2: 10, finalVolumeMl: 1 }, { areaCm2: 1, densityPerCm2: 10, finalVolumeMl: 1, stock: '5 mL' },
      { areaCm2: 1000, densityPerCm2: 1e6, finalVolumeMl: 1, stock: 1e6 }, { areaCm2: 2.5, densityPerCm2: 4e4, finalVolumeMl: 3, stock: 7.7e5, viabilityPct: 85.5 }, { areaCm2: 2.5, densityPerCm2: 4e4, finalVolumeMl: 3, stock: 7.7e5, viabilityPct: 100 }];
    for (const s of seeds) rec(f.seeding, s, () => calc.seeding(s));
    for (const p of [{ harvested: 1e7, areaCm2: 75, densityPerCm2: 2e4 }, { harvested: 1e7, viabilityPct: 80, areaCm2: 75, densityPerCm2: 2e4 }, { harvested: 0, areaCm2: 75, densityPerCm2: 2e4 }, { harvested: 1e6, viabilityPct: 0, areaCm2: 75, densityPerCm2: 2e4 }, { harvested: 1e6, areaCm2: 0, densityPerCm2: 2e4 },
      { harvested: 3e6, areaCm2: 1, densityPerCm2: 1e6 }, { harvested: 2.9999999999e6, areaCm2: 1, densityPerCm2: 1e6 }, { harvested: 1e6, viabilityPct: 100.5, areaCm2: 1, densityPerCm2: 1e5 }, { harvested: 5e5, areaCm2: 9.6, densityPerCm2: 5e4 }]) rec(f.passage, p, () => calc.passage(p));
    for (const g of [{ n0: 1e5, doublingHours: 24, n1: 1e6 }, { n0: 1e5, doublingHours: 24, hours: 48 }, { n0: 1e5, doublingHours: 18.5, hours: 100 }, { n0: 0, doublingHours: 24, n1: 5 }, { n0: 1, doublingHours: 0, n1: 5 }, { n0: 1, doublingHours: 24, n1: 0 }, { n0: 1, doublingHours: 24 }, { n0: 1, doublingHours: 24, hours: -1 },
      { n0: 1e6, doublingHours: 20, n1: 3e5 }, { n0: 3, doublingHours: 7, n1: 1e9 }, { n0: 2.5e5, doublingHours: 22, hours: 0 }, { n0: 2.5e5, doublingHours: 22, hours: 33.3 }]) rec(f.growth, g, () => calc.growth(g));
    out('calc', f);
  }
};
