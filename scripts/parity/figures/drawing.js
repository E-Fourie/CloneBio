'use strict';
// layout.js, a11y.js, charts.js and figures.js: the numbers behind the drawings and the drawing item lists themselves.
const fs = require('node:fs');
const path = require('node:path');

module.exports = function ({ write, makeRng, load, bits, root, hash }) {
  const small = out => (out.items.length <= 40 ? out : null);
  const L = load('layout'), A = load('a11y'), C = load('charts'), F = load('figures'), S = load('scene'), formats = load('formats'), digest = load('digest');
  const { rnd, int, pick, randSeq } = makeRng(0xf16a02);

  // ── layout ──
  const lay = { lanes: [], angles: [], lines: [], ticks: [], text: [], pack: [], primer: [], overlap: [], intervals: [] };
  const fnum = () => (rnd() < 0.5 ? int(0, 400) : Math.round(rnd() * 40000) / 100);
  for (let c = 0; c < 80; c++) {
    const n = int(50, 2000), items = Array.from({ length: int(0, 14) }, () => ({ parts: Array.from({ length: int(1, 3) }, () => { const a = int(0, n), b = rnd() < 0.2 ? int(0, n) : Math.min(n, a + int(1, 300)); return rnd() < 0.15 ? { from: a + 0.5, to: a + 0.5 + rnd() * 40 } : { from: a, to: b }; }) }));
    if (c === 0) items.push({ parts: [] });
    lay.lanes.push({ items, n, out: L.assignLanes(items, n) });
  }
  for (let c = 0; c < 60; c++) {
    const a = Array.from({ length: int(0, 12) }, () => rnd() * 7 - 0.5), gap = [0.05, 0.2, 0.6, 1.2][int(0, 3)];
    lay.angles.push({ a, gap, out: L.spreadAngles(a, gap) });
    const v = Array.from({ length: int(0, 12) }, () => Math.round(rnd() * 300)), mg = int(1, 40), lo = int(-20, 20), hi = int(120, 400);
    lay.lines.push({ v, mg, lo, hi, out: v.length ? L.spreadLine(v, mg, lo, hi) : null });
    const w = Array.from({ length: int(0, 14) }, () => Math.round(rnd() * 100)), gp = int(1, 25);
    lay.pack.push({ w, gp, out: L.packColumn(w, gp) });
  }
  for (const n of [0, 1, 7, 9, 10, 11, 99, 100, 101, 120, 121, 500, 999, 1000, 1001, 1200, 2657, 4999, 5000, 10000, 12345, 99999, 100000, 250000, 1e6, 3e6, 4641652, -5, 0.5]) for (const t of [undefined, 0, 5, 12, 10, 3]) lay.ticks.push({ n, t: t === undefined ? null : t, out: L.tickStep(n, t) });
  for (let c = 0; c < 80; c++) { const n = int(1, 3000), from = int(0, n), to = rnd() < 0.1 ? from : int(0, n); lay.text.push({ from, to, n, one: L.rangeText({ from, to }, n), many: L.locationsText([{ from, to }, { from: to, to: from }], n) }); }
  for (let c = 0; c < 100; c++) {
    const n = int(60, 1500), circular = rnd() < 0.6, o = { fwd: rnd() < 0.5, trim: int(0, 6), tail: int(0, 30), label: int(0, 40) };
    const locations = Array.from({ length: int(1, 2) }, () => { const f = int(0, n - 1), t = circular && rnd() < 0.3 ? int(0, f) : Math.min(n, f + int(1, 60)); return { from: f, to: t }; });
    lay.primer.push({ locations, n, circular, o, out: L.primerSpans(locations, n, circular, o) });
  }
  for (let c = 0; c < 120; c++) {
    const n = int(20, 400), parts = Array.from({ length: int(1, 4) }, () => { const a = int(1, n), b = rnd() < 0.2 ? int(1, n) : Math.min(n, a + int(0, 60)); return { from: a, to: b }; });
    lay.overlap.push({ parts, n, out: L.partsOverlap(parts, n) });
  }
  for (let c = 0; c < 20; c++) { const n = int(10, 100), r = { from: int(0, n), to: int(0, n) }; lay.intervals.push({ r, n, out: L.intervals(r, n) }); }
  write('tests/fixtures/parity-figures-layout.json', lay);

  // ── documents ──
  const NAMES = ['lacZ', 'AmpR', 'ori', 'a long annotation name that will need clipping at some point beyond the limit', 'café', 'Zeta', 'alpha', 'Alpha', 'Éclair', 'gene 1', 'gene 10', 'gene 2', 'T7 promoter', 'MCS'];
  const TYPES = ['CDS', 'gene', 'promoter', 'terminator', 'rep_origin', 'primer_bind', 'misc_feature', 'regulatory', 'source', 'RBS', 'weird_type'];
  const plain = d => ({
    name: d.name, molecule: d.molecule, seq: d.seq, circular: d.circular,
    features: d.features.map(f => { const o = { id: f.id, name: f.name, type: f.type, strand: f.strand, locations: f.locations.map(l => ({ from: l.from, to: l.to })) }; if (f.color) o.color = f.color; if (f.qualifiers && f.qualifiers.codon_start) o.qualifiers = { codon_start: f.qualifiers.codon_start }; return o; })
  });
  const randDoc = (i) => {
    const sizes = [0, 1, 25, 60, 90, 180, 600, 1500, 4000], n = i < 9 ? sizes[i] : pick(sizes.slice(2)), circular = rnd() < 0.55, protein = rnd() < 0.1;
    const seq = protein ? randSeq(n, 'ACDEFGHIKLMNPQRSTVWY') : randSeq(n);
    const features = [];
    for (let k = int(0, n ? 10 : 2); k > 0 && n > 3; k--) {
      const locs = []; let at = int(0, n - 1);
      for (let p = int(1, 3); p > 0; p--) { const len = int(1, Math.max(1, Math.min(n, 400))); let to = at + len; if (to > n) { if (circular && rnd() < 0.7) to -= n; else to = n; } locs.push({ from: at, to }); at = int(0, n - 1); }
      const type = pick(TYPES);
      const f = { id: features.length + 1, name: pick(NAMES), type, strand: pick([-1, 0, 1, 1]), locations: locs };
      if (rnd() < 0.7) f.color = pick(['#ff0000', '#3366cc', '#abc', 'green', '#b8bec6', 'oops']);
      if (type === 'CDS' && rnd() < 0.5) f.qualifiers = { codon_start: [String(pick([1, 2, 3]))] };
      features.push(f);
    }
    return { name: pick(['plasmid', 'a b', 'x'.repeat(75), 'café — map', 'seq <1> & "2"']), molecule: protein ? 'protein' : 'DNA', seq, circular: protein ? false : circular, features };
  };
  const docs = Array.from({ length: 36 }, (_, i) => randDoc(i));
  // real files
  const real = [];
  const dir = path.join(root, 'test', 'golden', 'seq');
  for (const f of fs.readdirSync(dir).sort()) {
    if (!/\.(gb|gp|embl|gff3)$/.test(f)) continue;
    try { const r = formats.parse(f, new Uint8Array(fs.readFileSync(path.join(dir, f)))); for (const d of r.docs.slice(0, 2)) if (d.seq.length && d.seq.length <= 6000) real.push({ file: f, doc: plain(d) }); } catch (e) { /* a file that is meant to fail */ }
  }

  // ── a11y ──
  const hexes = [...A.SAFE_COLOURS, '#000000', '#ffffff', '#1b2430', '#ff0000', '#00ff00', '#0000ff', '#808080', '#123456', '#fedcba'];
  for (let i = 0; i < 40; i++) hexes.push('#' + Math.floor(rnd() * 16777216).toString(16).padStart(6, '0'));
  const bad = ['red', '#12', '#12345g', '', '#FFF'];
  const a11y = { palettes: A.PALETTES, safe: A.SAFE_COLOURS, colour: [], ink: [], sim: [], pairs: [], sep: [], docs: [], move: [], describe: [], badHex: [] };
  for (const t of TYPES.concat(['tag', 'mRNA', 'enhancer', 'sig_peptide', 'misc_recomb', 'polyA_signal', 'protein_bind', 'toString'])) a11y.colour.push({ t, safe: A.paletteColour('safe', t) || null, std: A.paletteColour('standard', t) || null });
  for (const h of hexes.concat(bad)) {
    a11y.ink.push({ h, out: A.inkOn(h) });
    for (const kind of ['protan', 'deutan', 'tritan', 'none', 'odd']) { let o; try { o = A.simulate(h, kind); } catch (e) { o = { error: e.message }; } a11y.sim.push({ h, kind, out: o }); }
  }
  for (let i = 0; i < 80; i++) { const a = pick(hexes), b = pick(hexes); a11y.pairs.push({ a, b, contrast: A.contrast(a, b), de: A.deltaE(a, b) }); }
  for (let i = 0; i < 20; i++) { const cs = Array.from({ length: int(0, 6) }, () => pick(hexes)); for (const kind of ['none', 'protan', 'deutan', 'tritan', undefined]) { const o = A.minSeparation(cs, kind); a11y.sep.push({ cs, kind: kind || null, out: o === Infinity ? 'inf' : o }); } }
  a11y.sep.push({ cs: A.SAFE_COLOURS, kind: 'deutan', out: A.minSeparation(A.SAFE_COLOURS, 'deutan') });
  for (const b of bad) { for (const fn of ['contrast', 'deltaE']) { let o; try { A[fn](b, '#ffffff'); o = 'no error'; } catch (e) { o = e.message; } a11y.badHex.push({ fn, b, out: o }); } }
  for (const d of docs.slice(0, 20).concat(real.map(r => r.doc))) {
    const ord = A.orderFeatures(d).map(f => f.id), nxt = {};
    for (const f of d.features.slice(0, 3)) nxt[f.id] = [A.neighbour(d, f.id, 1), A.neighbour(d, f.id, -1)].map(x => (x ? x.id : null));
    const unk = [A.neighbour(d, 999, 1), A.neighbour(d, 999, -1)].map(x => (x ? x.id : null));
    a11y.docs.push({ doc: d, order: ord, nxt, unk, safe: A.recolour(d, 'safe').features.map(f => f.color), std: A.recolour(d, 'standard') === d });
    for (const f of d.features) if (f.locations.length) a11y.describe.push({ f, n: d.seq.length, molecule: d.molecule, out: A.describeFeature(f, d.seq.length, d.molecule), out2: A.describeFeature(f, d.seq.length) });
  }
  for (const key of ['ArrowDown', 'ArrowUp', 'ArrowLeft', 'ArrowRight', 'Home', 'End', 'PageDown', 'PageUp', 'x']) for (const [index, count, page] of [[0, 0, 0], [3, 20, 0], [0, 20, 5], [19, 20, 5], [8, 12, 7], [5, 1, undefined], [-3, 10, 3]]) a11y.move.push({ key, index, count, page: page === undefined ? null : page, out: A.moveIndex(index, key, count, page) });
  write('tests/fixtures/parity-figures-a11y.json', a11y);

  // ── charts ──
  const ch = { ticks: [], labels: [], nice: [], dots: [], curves: [] };
  for (let i = 0; i < 80; i++) { const lo = (rnd() - 0.4) * Math.pow(10, int(-6, 8)), hi = lo + (rnd() < 0.1 ? 0 : rnd() * Math.pow(10, int(-6, 8))), cnt = pick([undefined, 0, 4, 5, 6, 10]); ch.nice.push({ lo, hi, cnt: cnt === undefined ? null : cnt, out: C.niceTicks(lo, hi, cnt) }); }
  ch.nice.push({ lo: 0, hi: 0, cnt: null, out: C.niceTicks(0, 0) }, { lo: 5, hi: 5, cnt: 5, out: C.niceTicks(5, 5, 5) }, { lo: 0, hi: 1, cnt: 5, out: C.niceTicks(0, 1, 5) });
  for (const v of [0, 1, -1, 0.5, 1234567, 2e6, 1.5e-5, 0.0009, 0.001, 123456.789, 999999.9, 1e21, 3.14159265, -2500000, 1e-10, 0.1 + 0.2, 100, 7e-4]) ch.labels.push({ v, out: C.tickLabel(v) });
  for (let i = 0; i < 100; i++) { const v = (rnd() - 0.5) * Math.pow(10, int(-8, 9)); ch.labels.push({ v, out: C.tickLabel(v) }); }
  const vals = (n, m, s) => Array.from({ length: n }, () => Math.round((m + (rnd() + rnd() + rnd() - 1.5) * s) * 1000) / 1000);
  for (let i = 0; i < 24; i++) {
    const groups = Array.from({ length: i === 0 ? 0 : int(1, 4) }, (_, g) => ({ name: pick(['Control', 'Treated', 'g' + g, 'café', 'A&B']), values: vals(pick([0, 1, 2, 3, 5, 12, 30]), int(0, 50), pick([0.5, 3, 12])) }));
    if (i === 3) groups.push({ name: 'junk', values: [1, '2', null, NaN, Infinity, 4, true] });
    if (i === 4) groups[0] = { name: 7, values: [] };
    const o = { groups, interval: pick(['ci', 'sd', 'sem', 'none', undefined, 'weird']), level: pick([undefined, 0.9, 0.99, 0.95]), width: pick([undefined, 360, 640]), height: pick([undefined, 300]) };
    if (rnd() < 0.7) o.title = pick(['Fig <1>', 'Growth', '']); if (rnd() < 0.7) o.yLabel = 'OD600';
    if (i === 5) o.level = 1.5;
    let out; try { out = C.dotPlot(o); } catch (e) { out = { error: e.message }; }
    ch.dots.push({ spec: JSON.parse(JSON.stringify(o)), error: out.error || null, items: out.error ? null : small(out), svg: out.error ? null : hash(S.toSvg(out)), pdf: out.error ? null : hash(Buffer.from(S.toPdf(out)).toString('latin1'), 'latin1') });
  }
  const curveKinds = [{ kind: 'line', a: 1, b: 2 }, { kind: 'logistic', a: 0.1, b: 1.5, c: 10, d: 5 }, { kind: 'nan', a: 3, b: 0.5 }, { kind: 'none' }];
  const curveFn = k => (k.kind === 'line' ? x => k.a + k.b * x : k.kind === 'logistic' ? x => k.d + (k.a - k.d) / (1 + Math.pow(x / k.c, k.b)) : k.kind === 'nan' ? x => (x < 5 ? NaN : k.a + k.b * x) : undefined);
  const bandFn = (k, w) => (k.kind === 'none' ? undefined : x => { const y = curveFn(k)(x); return Number.isFinite(y) && x > 1 ? [y - w, y + w] : null; });
  for (let i = 0; i < 22; i++) {
    const k = pick(curveKinds), logX = rnd() < 0.4;
    const points = Array.from({ length: i === 0 ? 0 : int(1, 14) }, () => ({ x: logX ? Math.pow(10, rnd() * 3) : rnd() * 20, y: rnd() * 10, group: pick([undefined, 'a', 'b', 3, null]) }));
    if (i === 2) points.push({ x: 'x', y: 1 }, null, { x: 0, y: 2 }, { x: NaN, y: 1 }, { x: -1, y: 4 });
    if (i === 6) for (const p of points) p.x = 4;
    const o = { points, logX, width: pick([undefined, 500]), height: pick([undefined, 320]), notes: pick([[], ['a note'], ['one', 'two <&>']]), curve: curveFn(k), band: i % 3 === 0 ? bandFn(k, 0.7) : undefined };
    if (rnd() < 0.8) o.title = 'Fit'; if (rnd() < 0.8) o.xLabel = 'time'; if (rnd() < 0.8) o.yLabel = 'signal';
    const out = C.curvePlot(o), spec = JSON.parse(JSON.stringify(Object.assign({}, o, { curve: undefined, band: undefined })));
    ch.curves.push({ spec, curve: k, band: o.band ? 0.7 : null, items: small(out), svg: hash(S.toSvg(out)), pdf: hash(Buffer.from(S.toPdf(out)).toString('latin1'), 'latin1') });
  }
  write('tests/fixtures/parity-figures-charts.json', ch);

  // ── figures ──
  const fg = { maps: [], rows: [], gels: [], reports: [], sectors: [], headings: [] };
  const mapCase = (doc, opts) => { const out = F.mapScene(JSON.parse(JSON.stringify(doc)), opts); return { doc, opts: opts || null, items: small(out), svg: hash(S.toSvg(out)), pdf: out.items.length <= 300 ? hash(Buffer.from(S.toPdf(out)).toString('latin1'), 'latin1') : null }; };
  const siteOpts = (d) => { const names = ['EcoRI', 'BamHI', 'HindIII', 'XbaI', 'SalI']; let sites = []; if (d.seq.length && d.molecule !== 'protein') { const r = digest.digest(d, names, {}); sites = r.cuts.map((c, i) => ({ name: c.enzymes[0], pos: c.pos, count: pick([1, 1, 2, undefined]) })); } return sites; };
  for (let i = 0; i < docs.length; i++) {
    const d = docs[i], sites = rnd() < 0.5 ? siteOpts(d) : [];
    if (rnd() < 0.2 && sites.length) sites.push({ name: 'Bad', pos: null });
    const opts = pick([undefined, {}, { sites }, { sites, palette: 'safe' }, { primers: false, sites }, { width: 1400, sites }, { width: 300 }]);
    fg.maps.push(mapCase(d, opts));
  }
  for (const r of real) { const sites = siteOpts(r.doc); fg.maps.push(mapCase(r.doc, { sites }), mapCase(r.doc, { sites, palette: 'safe', width: 1200 })); }
  const rowOpts = [undefined, { perRow: 10 }, { perRow: 37, group: 0 }, { perRow: 60, complement: true }, { perRow: 120, group: 5, translations: false }, { perRow: 500, pageWidth: 320 }, { fit: true }, { pageHeight: 260, margin: 20 }, { palette: 'safe', complement: true, fit: true }, { perRow: 'x' }, { perRow: 7.6 }];
  for (const d of docs.slice(0, 30).concat(real.slice(0, 16).map(r => r.doc))) {
    const o = pick(rowOpts), out = F.rowsPages(JSON.parse(JSON.stringify(d)), o);
    fg.rows.push({ doc: d, opts: o || null, info: out.info, items: out.pages.length === 1 ? small(out.pages[0]) : null, svg: out.pages.map(p => hash(S.toSvg(p))), pdf: hash(Buffer.from(S.toPdf(out.pages)).toString('latin1'), 'latin1') });
  }
  for (const d of docs.slice(30)) { const out = F.rowsPages(JSON.parse(JSON.stringify(d)), { perRow: 30 }); fg.rows.push({ doc: d, opts: { perRow: 30 }, info: out.info, items: null, svg: out.pages.map(p => hash(S.toSvg(p))), pdf: null }); }
  const gelSpecs = [];
  const lad = (name) => ({ label: name, kind: 'ladder', bands: [10000, 8000, 6000, 5000, 4000, 3000, 2000, 1500, 1000, 500, 250].map(s => ({ size: s, intensity: s === 3000 ? 1 : 0.62 })) });
  for (let i = 0; i < 20; i++) {
    const lanes = [lad('1 kb ladder')];
    for (let k = int(0, 7); k > 0; k--) lanes.push(rnd() < 0.15 ? { label: '', kind: 'sample', bands: [], empty: true } : { label: pick(['EcoRI digest of a long named plasmid sample number three', 'uncut', 'café — lane', 'a b c']), kind: 'sample', bands: Array.from({ length: int(0, 5) }, () => ({ size: pick([100, 450, 1000, 2657, 15000, 60, 40000]), count: pick([1, 1, 2, 3, undefined]), intensity: pick([undefined, 0.5, 1, 0.12]) })) });
    if (rnd() < 0.5) lanes.push(lad('ladder 2'));
    gelSpecs.push({ lanes, percent: pick([undefined, 0.5, 0.8, 1, 1.3, 2, 3, 5]), stain: pick([undefined, 'white', 'orange', 'ink', 'nope']), ladderLabels: pick([undefined, false, true]), spread: pick([undefined, 1, 1.5, 0.6, 0]), exposure: pick([undefined, 1, 2, 0.5]) });
  }
  gelSpecs.push({ lanes: [] }, {});
  for (const g of gelSpecs) { const out = F.gelScene(JSON.parse(JSON.stringify(g))); fg.gels.push({ spec: JSON.parse(JSON.stringify(g)), items: small(out), svg: hash(S.toSvg(out)), pdf: hash(Buffer.from(S.toPdf(out)).toString('latin1'), 'latin1'), headings: F.headings(g.lanes || []) }); }
  fg.headings.push(F.headings([{ kind: 'ladder' }, { kind: 'sample' }, { empty: true }, { kind: 'sample' }]));
  const reports = [
    { title: 'Gel report', sections: [{ heading: 'What was measured', lines: ['File: a.png', 'a very long line that needs to wrap because it goes on and on and on across the width of the page and then some more words to be sure it wraps twice at least ok'] }, { heading: 'Bands', lines: [] }] },
    { title: 'x'.repeat(100), sections: [] },
    { title: 'café', sections: [{ heading: 'H', lines: ['', '   ', 'word with nbsp spaces'] }] }
  ];
  for (const r of reports) { const out = F.reportScene(r); fg.reports.push({ report: r, items: small(out), svg: hash(S.toSvg(out)) }); }
  for (let i = 0; i < 30; i++) { const a = [rnd() * 300, rnd() * 300, 60 + rnd() * 50, 100 + rnd() * 50, 0, 0], a0 = rnd() * 6, a1 = a0 + 0.01 + rnd() * 5.5, tip = pick([null, 'end', 'start']), head = rnd() * 0.3; fg.sectors.push({ a: [a[0], a[1], a[2], a[3], a0, a1], tip, head, out: F.sector(a[0], a[1], a[2], a[3], a0, a1, tip, head) }); }
  write('tests/fixtures/parity-figures-figures.json', fg);
};
