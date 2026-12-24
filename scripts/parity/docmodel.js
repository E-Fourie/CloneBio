// Parity fixtures for the document-model group: edit, oplog, idpatch, docdiff, records, rows, find, orfs, featuredetect, clip,
// transfer, session, provenance, inventory, plus the data tables featuredetect needs.
// Run by scripts/rust-parity-gen.js; writes crates/clonebio-core/tests/fixtures/parity-docmodel-*.json and data/*.json.
// The Rust side is crates/clonebio-core/tests/parity_docmodel.rs.
'use strict';
const fs = require('node:fs');
const path = require('node:path');

module.exports = function (ctx) {
  const { write, makeRng, core, root } = ctx;
  const R = n => require(path.join(core, n + '.js'));
  const dna = R('dna'), edit = R('edit'), oplog = R('oplog'), idpatch = R('idpatch'), docdiff = R('docdiff'), records = R('records'), rows = R('rows');
  const find = R('find'), orfs = R('orfs'), fd = R('featuredetect'), clip = R('clip'), transfer = R('transfer'), session = R('session');
  const prov = R('provenance'), inventory = R('inventory'), formats = R('formats'), align = R('align'), qr = R('qr'), enz = R('enzymes');
  const J = v => (v === undefined ? undefined : JSON.parse(JSON.stringify(v)));
  const attempt = f => { try { const v = f(); return { ok: v === undefined ? null : J(v) }; } catch (e) { return { err: e.message }; } };
  const out = (name, obj) => write('tests/fixtures/parity-docmodel-' + name + '.json', obj);

  // ── data tables ──
  const featureLibrary = require(path.join(root, 'app/js/data/feature-library.js'));
  const proteinFeatures = require(path.join(root, 'app/js/data/protein-features.js'));
  const proteinTags = require(path.join(root, 'app/js/data/protein-tags.js'));
  write('data/feature-library.json', featureLibrary);
  write('data/protein-features.json', proteinFeatures);
  write('data/protein-tags.json', proteinTags);

  // ── random documents ──
  const TYPES = ['CDS', 'CDS', 'gene', 'promoter', 'misc_feature', 'rep_origin', 'terminator', 'primer_bind', 'source', 'mat_peptide', 'regulatory'];
  function randLoc(r, n, circular, strand) {
    const k = r.rnd();
    if (n < 4) { const f = r.int(0, Math.max(0, n - 1)); return { from: f, to: Math.min(n, f + 1), strand }; }
    if (k < 0.08) { const p = r.int(0, n); return { from: p, to: p, strand, site: true }; }
    if (circular && k < 0.2) { const half = Math.floor(n / 2); const p = { from: r.int(half + 1, n - 1), to: r.int(1, half), strand }; if (r.rnd() < 0.3) p.openTo = true; if (r.rnd() < 0.2) p.toMin = r.int(0, p.to); return p; }
    if (k < 0.24) return { from: 0, to: n, strand };
    const from = r.int(0, n - 1), to = r.int(from + 1, n);
    const p = { from, to, strand };
    if (r.rnd() < 0.1) p.openFrom = true;
    if (r.rnd() < 0.1) p.openTo = true;
    if (r.rnd() < 0.08) p.fromMax = r.int(from, Math.min(from + 3, n - 1));
    if (r.rnd() < 0.08) p.toMin = r.int(Math.max(0, to - 3), to);
    if (to > from && r.rnd() < 0.05) p.pick = true;
    return p;
  }
  function randFeature(r, n, circular, id) {
    const strand = r.pick([-1, 0, 1, 1]);
    const parts = r.rnd() < 0.7 ? 1 : r.int(2, 3);
    const locations = [];
    for (let i = 0; i < parts; i++) locations.push(randLoc(r, n, circular, r.rnd() < 0.9 ? strand : r.pick([-1, 1])));
    const type = r.pick(TYPES), name = r.rnd() < 0.85 ? r.pick(['lacZ', 'AmpR', 'ori', 'T7 promoter', 'tag', 'my gene', 'x', 'Zeta']) + (r.rnd() < 0.3 ? String(r.int(1, 9)) : '') : undefined;
    const qualifiers = {};
    if (name && r.rnd() < 0.5) qualifiers.label = [name];
    if (r.rnd() < 0.3) qualifiers.translation = ['MKV*'];
    if (r.rnd() < 0.3) qualifiers.note = r.rnd() < 0.5 ? ['a note'] : ['one', 'two'];
    if (r.rnd() < 0.15) qualifiers.codon_start = [String(r.int(1, 3))];
    if (r.rnd() < 0.1) qualifiers.gene = ['geneX'];
    const f = { id, type, name, strand, locations, qualifiers, color: r.rnd() < 0.7 ? '#' + r.int(100000, 999999) : undefined };
    if (r.rnd() < 0.15) f.locOp = r.pick(['join', 'order']);
    if (r.rnd() < 0.08) f.qOrder = ['label', 'note'];
    if (r.rnd() < 0.05) f.remote = 'join(1..3,X12345.1:4..9)';
    return J(f);
  }
  function randDoc(r, o = {}) {
    const protein = !!o.protein;
    const n = o.n || r.int(10, 140);
    const circular = protein ? false : (o.circular !== undefined ? o.circular : r.rnd() < 0.5);
    const seq = protein ? r.randSeq(n, 'ACDEFGHIKLMNPQRSTVWY') : r.randSeq(n);
    const nf = o.features !== undefined ? o.features : r.int(0, 6);
    const features = [];
    for (let i = 0; i < nf; i++) features.push(randFeature(r, n, circular, i + 1));
    const doc = { name: r.rnd() < 0.9 ? 'doc' + r.int(1, 99) : undefined, molecule: protein ? 'protein' : 'DNA', seq, circular, features };
    if (r.rnd() < 0.7) {
      doc.primers = [];
      for (let i = r.int(0, 2); i > 0; i--) { const l = randLoc(r, n, circular, r.pick([-1, 1])); doc.primers.push({ name: 'P' + r.int(1, 5), seq: r.randSeq(r.int(8, 20)), from: l.from, to: l.to, binding: [l] }); }
    }
    if (r.rnd() < 0.5) {
      doc.meta = { definition: r.rnd() < 0.3 ? '.' : 'a definition', comment: r.rnd() < 0.3 ? 'a comment' : undefined };
      if (r.rnd() < 0.5) doc.meta.locus = { name: 'L', date: '01-JAN-2020', topology: 'circular' };
      if (r.rnd() < 0.4) doc.meta.caseRuns = [[r.int(0, 3), r.int(4, 8)], [r.int(9, 12), r.int(12, 20)]];
      if (r.rnd() < 0.3) doc.meta.extra = { droppedFeatures: [randFeature(r, n, circular, 99)], other: [1, 2] };
      if (r.rnd() < 0.4) doc.meta.source = { qualifiers: { organism: ['Escherichia coli'], clonebio_location: r.rnd() < 0.5 ? ['Freezer 2, box 4, B3'] : undefined } };
    }
    return J(doc);
  }
  const goldDir = path.join(root, 'test', 'golden', 'seq');
  const goldFiles = fs.readdirSync(goldDir).filter(f => !/^(empty\.fa|one-base\.fa)$/.test(f)).sort();
  const goldDocs = [];
  for (const f of goldFiles) {
    try { const res = formats.parse(f, fs.readFileSync(path.join(goldDir, f))); for (const d of res.docs.slice(0, 2)) goldDocs.push({ file: f, doc: J(d) }); } catch (_) { /* a file the reader refuses is not a document */ }
  }
  const smallGold = goldDocs.filter(g => JSON.stringify(g.doc).length < 9000);

  // ════════════════ edit ════════════════
  {
    const r = makeRng(101), cases = [];
    const addCase = (doc, from, to, text) => cases.push({ doc, from, to, text, expected: attempt(() => edit.replaceRange(J(doc), from, to, text)) });
    for (let i = 0; i < 110; i++) {
      const doc = randDoc(r), n = doc.seq.length;
      const bounds = [0, n];
      for (const f of doc.features) for (const l of f.locations) bounds.push(l.from, l.to);
      const pickPos = () => r.rnd() < 0.5 ? r.pick(bounds) : r.int(0, n);
      let a = pickPos(), b = r.rnd() < 0.4 ? a : pickPos();
      if (b < a) [a, b] = [b, a];
      const text = r.rnd() < 0.3 ? '' : r.randSeq(r.int(1, 12));
      addCase(doc, a, b, text);
    }
    for (let i = 0; i < 12; i++) { const doc = randDoc(r); addCase(doc, r.pick([-1, 5, doc.seq.length + 1]), r.pick([0, 3, doc.seq.length + 2]), 'AC'); }
    for (const g of smallGold) for (let k = 0; k < 2; k++) { const n = g.doc.seq.length, a = r.int(0, n), b = Math.min(n, a + r.pick([0, 0, 1, 5, 40])); addCase(g.doc, a, b, r.rnd() < 0.3 ? '' : r.randSeq(r.int(1, 9))); }
    // an unusual character in the inserted text, counted the way JS counts it
    addCase({ name: 'u', molecule: 'DNA', seq: 'ACGTACGT', circular: false, features: [{ id: 1, type: 'gene', strand: 1, locations: [{ from: 2, to: 6, strand: 1 }], qualifiers: {} }] }, 3, 3, '\u00e9\ud83d\ude00');
    const check = [], alphabet = 'ACGTUacgtu xyz 123*\n-RYN\u00df\u01c6\u00a0';
    for (let i = 0; i < 80; i++) { const raw = r.randSeq(r.int(0, 30), alphabet); for (const molecule of ['DNA', 'protein']) check.push({ molecule, raw, expected: J(edit.checkInsert({ molecule }, raw)) }); }
    const map = [];
    for (let from = 0; from <= 6; from++) for (let to = from; to <= 7; to++) for (const L of [0, 1, 3]) for (const a of [0, 2, 3, 4, 6, 7, 9]) map.push([a, from, to, L, edit.mapStart(a, from, to, L), edit.mapEnd(a, from, to, L)]);
    out('edit', { replace: cases, check, map });
  }

  // ════════════════ oplog ════════════════
  {
    const r = makeRng(202);
    const randSel = () => (r.rnd() < 0.7 ? { from: r.int(0, 9), to: r.int(0, 9) } : undefined);
    const mutate = doc => {
      const k = r.int(0, 8), d = J(doc), n = d.seq.length;
      if (k <= 2 && n > 0) { const a = r.int(0, n), b = Math.min(n, a + r.pick([0, 0, 1, 3])); return J(edit.replaceRange(d, a, b, r.rnd() < 0.3 ? '' : r.randSeq(r.int(1, 4)))); }
      if (k === 3) { d.name = 'renamed' + r.int(1, 5); return d; }
      if (k === 4) { d.circular = !d.circular; return d; }
      if (k === 5) { d.features.push(randFeature(r, Math.max(n, 4), !!d.circular, 100 + r.int(0, 50))); return d; }
      if (k === 6 && d.features.length) { d.features.splice(r.int(0, d.features.length - 1), 1); return d; }
      if (k === 7) { d.meta = Object.assign({}, d.meta, { definition: 'def' + r.int(1, 4), locus: { date: 'D' + r.int(1, 9) } }); return d; }
      d.extraField = r.rnd() < 0.5 ? { a: r.int(1, 3) } : [1, 2, r.int(1, 3)];
      return d;
    };
    const summary = h => ({
      events: J(h.events()), ops: J(h.ops()), snapshot: J(h.snapshot()), list: J(h.list()), archive: J(h.archive()), verify: h.verify(),
      canUndo: h.canUndo(), canRedo: h.canRedo(), current: J(h.current())
    });
    const mkClock = () => { let t = 1000; return () => (t += 7); };
    const scenarios = [], restores = [];
    for (let s = 0; s < 12; s++) {
      const doc0 = randDoc(r, { n: r.int(6, 40), features: r.int(0, 3) });
      const limit = r.pick([undefined, undefined, 2, 3, 5, 300]);
      const sel0 = randSel();
      const h = oplog.createHistory(J(doc0), sel0, limit, mkClock());
      const steps = [];
      let cur = doc0;
      for (let k = r.int(2, 12); k > 0; k--) {
        const a = r.rnd();
        if (a < 0.5) {
          const next = mutate(cur), sel = randSel(), before = randSel(), label = r.rnd() < 0.6 ? 'step ' + r.int(1, 9) : undefined;
          h.commit(J(next), J(sel), J(before), label);
          steps.push({ op: 'commit', next, sel: J(sel), before: J(before), label });
          cur = next;
        } else if (a < 0.65) { const res = J(h.undo()); steps.push({ op: 'undo', res }); if (res) cur = res.doc; }
        else if (a < 0.77) { const res = J(h.redo()); steps.push({ op: 'redo', res }); if (res) cur = res.doc; }
        else if (a < 0.87) { const i = r.pick([-1, 0, 1, 2, 3, 4, 5, 99]); const res = J(h.goto(i)); steps.push({ op: 'goto', i, res }); if (res) cur = res.doc; }
        else if (a < 0.92) { h.dropCache(); steps.push({ op: 'dropCache' }); }
        else { steps.push({ op: 'summary', res: summary(h) }); }
      }
      const sc = { doc: J(doc0), selection: J(sel0), limit, steps, final: summary(h) };
      scenarios.push(sc);
      // a history written out and read back: load into an empty history, and restore against the document as it is now
      const snap = J(h.snapshot()), now = J(h.current().doc);
      const h2 = oplog.createHistory(J(doc0), sel0, limit, mkClock());
      sc.load = attempt(() => { h2.load(J(snap.ops), snap.at); return summary(h2); });
      const rest = (label, current, saved) => restores.push({ label, current, saved, selection: J(sel0), limit, expected: attempt(() => summary(oplog.restore(J(current), J(saved), sel0, limit, mkClock()))) });
      rest('same', now, snap);
      const hdr = J(now); hdr.meta = Object.assign({}, hdr.meta, { locus: { date: 'later' }, saved: true });
      rest('header changed', hdr, snap);
      const moved = J(now); moved.seq = moved.seq + 'A';
      rest('sequence changed', moved, snap);
      const alt = J(now); alt.name = 'something else';
      rest('name changed', alt, snap);
      rest('at past the end', now, { ops: snap.ops, at: snap.ops.length + 1 });
      rest('at not whole', now, { ops: snap.ops, at: 0.5 });
      rest('no ops', now, { at: 0 });
      if (snap.ops.length) { rest('at zero with edits', now, { ops: snap.ops, at: 0 }); const bad = J(snap); bad.ops[0].patch.seq = { at: 0, del: 'ZZZ', ins: '' }; rest('record that does not fit', now, bad); }
    }
    // load errors
    const loadErrors = [];
    {
      const doc0 = randDoc(r, { n: 12, features: 1 });
      const tryLoad = (label, f) => { const h = oplog.createHistory(J(doc0), null, undefined, mkClock()); loadErrors.push({ label, doc: doc0, expected: attempt(() => f(h)) }); };
      tryLoad('not an array', h => h.load('x', 0));
      tryLoad('at not an integer', h => h.load([], 1.5));
      tryLoad('at too large', h => h.load([], 1));
      tryLoad('after an edit', h => { h.commit(J(Object.assign({}, doc0, { name: 'q' })), null, null, 'x'); h.load([], 0); });
      tryLoad('empty', h => { h.load([], 0); return summary(h); });
    }
    // patches
    const patches = [];
    for (let i = 0; i < 40; i++) {
      const a = randDoc(r, { n: r.int(4, 30) });
      const b = r.rnd() < 0.15 ? randDoc(r, { n: r.int(4, 30) }) : mutate(a);
      const patch = oplog.makePatch(J(a), J(b));
      const unrelated = randDoc(r, { n: r.int(4, 30) });
      patches.push({
        a, b, patch: J(patch), kind: oplog.kindOf(patch), inverted: J(oplog.invert(patch)),
        forwards: attempt(() => oplog.applyPatch(J(a), patch)), backwards: attempt(() => oplog.applyPatch(J(b), patch, true)),
        wrong: attempt(() => oplog.applyPatch(J(unrelated), patch)), unrelated,
        headerFree: attempt(() => oplog.applyPatch(J(a), patch, false, true)), headerFreeBack: attempt(() => oplog.applyPatch(J(b), patch, true, true))
      });
    }
    const equal = [];
    for (let i = 0; i < 60; i++) { const a = randDoc(r, { n: 8 }), b = r.rnd() < 0.4 ? J(a) : mutate(a); equal.push({ a, b, eq: oplog.deepEqual(a, b) }); }
    equal.push({ a: { x: [1, { y: 2 }] }, b: { x: [1, { y: 2 }] }, eq: true }, { a: { x: [1] }, b: { x: [1, 2] }, eq: false }, { a: null, b: {}, eq: false }, { a: 1, b: 1.0, eq: true }, { a: [], b: {}, eq: false });
    out('oplog', { scenarios, restores, loadErrors, patches, equal });
  }

  // ════════════════ docdiff ════════════════
  {
    const r = makeRng(303), cases = [];
    const tweak = (d, r) => {
      const k = r.int(0, 7);
      if (k === 0 && d.features.length) d.features[r.int(0, d.features.length - 1)].name = 'renamed';
      else if (k === 1 && d.features.length) d.features[r.int(0, d.features.length - 1)].type = 'misc_feature';
      else if (k === 2 && d.features.length) d.features[r.int(0, d.features.length - 1)].strand = r.pick([-1, 0, 1]);
      else if (k === 3 && d.features.length) d.features[r.int(0, d.features.length - 1)].qualifiers.note = ['edited'];
      else if (k === 4 && d.features.length) d.features.splice(r.int(0, d.features.length - 1), 1);
      else if (k === 5) d.features.push(randFeature(r, Math.max(4, d.seq.length), !!d.circular, 200));
      else if (k === 6 && d.features.length) { const l = d.features[0].locations[0]; if (l && l.from < l.to) { l.from = Math.max(0, l.from - 1); } }
      else if (k === 7) { d.name = r.pick(['other', '', undefined]); }
      return d;
    };
    const addPair = (a, b, opts) => cases.push({ a, b, opts, expected: attempt(() => docdiff.diff(J(a), J(b), opts)) });
    for (let i = 0; i < 60; i++) {
      const a = randDoc(r, { n: r.int(20, 160) });
      let b = J(a);
      for (let k = r.int(0, 3); k > 0; k--) { const n = b.seq.length, x = r.int(0, n), y = Math.min(n, x + r.pick([0, 1, 2, 5])); b = J(edit.replaceRange(b, x, y, r.rnd() < 0.3 ? '' : r.randSeq(r.int(1, 6)))); }
      for (let k = r.int(0, 2); k > 0; k--) tweak(b, r);
      if (r.rnd() < 0.15) b.circular = !b.circular;
      if (r.rnd() < 0.1) b.molecule = 'protein';
      if (r.rnd() < 0.25) { b.primers = (b.primers || []).concat([{ name: 'new', seq: 'ACGTACGT', binding: [] }]); if (r.rnd() < 0.5 && a.primers && a.primers.length) b.primers[0] = Object.assign({}, b.primers[0], { seq: 'TTTT' }); }
      addPair(a, b, r.pick([undefined, {}, { maxText: 4 }, { maxText: 200 }]));
    }
    for (let i = 0; i < 12; i++) addPair(randDoc(r), randDoc(r), undefined);
    for (const g of smallGold.slice(0, 10)) { const b = J(g.doc); const n = b.seq.length; const x = r.int(0, n); const nb = J(edit.replaceRange(b, x, Math.min(n, x + 3), 'ACG')); addPair(g.doc, nb, undefined); }
    const seqCases = [];
    const mutateSeq = (s, k) => { let t = s; for (let i = 0; i < k && t.length; i++) { const p = r.int(0, t.length - 1), m = r.int(0, 2); if (m === 0) t = t.slice(0, p) + r.randSeq(1) + t.slice(p + 1); else if (m === 1) t = t.slice(0, p) + t.slice(p + r.int(1, 4)); else t = t.slice(0, p) + r.randSeq(r.int(1, 5)) + t.slice(p); } return t; };
    for (let i = 0; i < 60; i++) { const a = r.randSeq(r.int(0, 300)), b = r.rnd() < 0.1 ? r.randSeq(r.int(0, 300)) : mutateSeq(a, r.int(0, 12)); seqCases.push({ a, b, expected: J(docdiff.seqEdits(a, b)) }); }
    { const a = r.randSeq(3200); let b = ''; for (let i = 0; i < a.length; i++) b += i % 4 === 0 ? (a[i] === 'A' ? 'C' : 'A') : a[i]; seqCases.push({ a, b, expected: J(docdiff.seqEdits(a, b)) }); addPair({ name: 'big', molecule: 'DNA', seq: a, circular: false, features: [] }, { name: 'big', molecule: 'DNA', seq: b, circular: false, features: [] }, { maxText: 7 }); }
    const mapPos = [];
    for (let i = 0; i < 100; i++) { const edits = []; let at = 0; for (let k = r.int(0, 4); k > 0; k--) { at += r.int(0, 8); const del = r.randSeq(r.pick([0, 0, 1, 3])), ins = r.randSeq(r.pick([0, 1, 2, 4])); edits.push({ at, del, ins }); at += del.length; } const p = r.int(0, at + 6); mapPos.push({ edits, p, start: docdiff.mapPos(p, false, edits), end: docdiff.mapPos(p, true, edits) }); }
    out('docdiff', { cases, seqCases, mapPos });
  }

  // ════════════════ records ════════════════
  {
    const r = makeRng(404);
    const scan = [], reads = [];
    const texts = [];
    for (const f of goldFiles) texts.push({ name: f, text: fs.readFileSync(path.join(goldDir, f), 'utf8') });
    texts.push({ name: 'empty.fa', text: '' }, { name: 'one-base.fa', text: fs.readFileSync(path.join(goldDir, 'one-base.fa'), 'utf8') });
    const lines = ['LOCUS       rec1   120 bp    DNA     circular', 'LOCUS', 'LOCUS  x', 'LOCUS  y 1e3 bp', 'LOCUS  z 0x10', 'LOCUSX y 5', 'ID   AB1; SV 1; linear; DNA; STD; UNC; 240 BP.', 'ID   ;', 'ID   Q1; 77 aa', 'ID   noo 12 BPS', '>seq1 desc', '>', '> spaced name', ';comment', 'ACGT ACGT', '  acgt  ', '', 'ORIGIN', '//', 'FEATURES   x', '\u00e9\u00e8 text', '\ud83d\ude00 emoji', '\t>tab'];
    for (let i = 0; i < 35; i++) {
      const lead = r.pick(['', '', '\n', '  \n', '\ufeff', 'preamble\n']);
      let t = lead;
      for (let k = r.int(0, 14); k > 0; k--) t += r.pick(lines) + r.pick(['\n', '\n', '\r\n', '\r']);
      if (r.rnd() < 0.3) t += r.randSeq(r.int(1, 700)) + '\n';
      texts.push({ name: 'fuzz' + i, text: t });
    }
    texts.push({ name: 'long line', text: '>x\n' + 'ACGT'.repeat(200) + '\n>y\n' + 'A'.repeat(1000) });
    texts.push({ name: 'many', text: Array.from({ length: 300 }, (_, i) => '>r' + i + '\nACGTACGT').join('\n') });
    for (const t of texts) {
      const res = records.scan(t.text);
      scan.push({ name: t.name, text: t.text, expected: J(res) });
      if (/\.(gb|gbk|embl|gp|fa|faa)$/.test(t.name) && res.records.length && t.text.length < 6000) {
        for (const entry of res.records.slice(0, 3)) {
          const slice = t.text.slice(entry.start, entry.end), fileName = r.pick([undefined, t.name, '']);
          reads.push({ text: t.text, entry: J(entry), fileName, slice, expected: attempt(() => records.read(t.text, entry, fileName)) });
        }
      }
    }
    const windows = [];
    const docs = [...goldDocs.slice(0, 12).map(g => g.doc)];
    for (let i = 0; i < 35; i++) docs.push(randDoc(r, { n: r.int(10, 200) }));
    for (const d of docs) {
      const n = d.seq.length;
      for (let k = 0; k < 2; k++) {
        let from = r.int(0, n - 1), to = r.int(from + 1, n);
        if (k === 1) { from = r.pick([0, from, -1]); to = r.pick([to, n, n + 1, from]); }
        windows.push({ doc: d, from, to, expected: attempt(() => records.windowOf(J(d), from, to)) });
      }
    }
    const lists = [];
    for (const [length, size] of [[10, 3], [10, 10], [10, 11], [0, 5], [100, 1], [7, 0], [7, -2], [1000, 250], [5, 3]]) lists.push({ length, size, expected: attempt(() => records.windowList(length, size)) });
    out('records', { scan, reads, windows, lists });
  }

  // ════════════════ rows ════════════════
  {
    const r = makeRng(505), cases = [];
    const sizesList = [undefined, { base: 20, comp: 10, featureLane: 12, transLane: 14, gap: 5 }];
    const docs = [...goldDocs.filter(g => g.doc.seq.length < 3000).slice(0, 10).map(g => g.doc)];
    for (let i = 0; i < 50; i++) {
      const d = randDoc(r, { n: r.int(5, 400), features: r.int(0, 8) });
      // give some coding annotations a real reading frame
      for (const f of d.features) if (f.type === 'CDS' && r.rnd() < 0.5) f.strand = r.pick([-1, 1]);
      docs.push(d);
    }
    docs.push({ name: 'prot', molecule: 'protein', seq: 'MKVLAAGIVGLLLAQPSTR', circular: false, features: [{ id: 1, type: 'CDS', strand: 1, locations: [{ from: 0, to: 12, strand: 1 }], qualifiers: {} }] });
    docs.push({ name: 'empty', molecule: 'DNA', seq: '', circular: false, features: [] });
    for (const doc of docs) {
      const o = { perRow: r.pick([10, 20, 37, 60, 100, 500, 9, 1000, 60.4]), group: r.pick([5, 10]), translations: r.rnd() < 0.8, complement: r.rnd() < 0.4, maxLanes: r.pick([40, 1, 2]) };
      const d = J(doc);
      const m = rows.buildModel(d, o);
      const rowList = [];
      for (let i = 0; i < Math.min(m.rowCount, 40); i++) rowList.push(J(m.row(i)));
      const bad = [-1, m.rowCount, 1.5].map(i => attempt(() => m.row(i)));
      const sizes = r.pick(sizesList), page = r.pick([100, 300, 1000]);
      const h = rows.heights(m, sizes);
      const tops = Array.from(h.tops);
      const scrolls = [[0, 100, undefined], [50, 80, 0], [tops[tops.length - 1] || 0, 200, undefined], [123.5, 40, 5], [-20, 30, undefined]].map(([top, view, over]) => ({ top, view, over, res: J(rows.windowRows(h.tops, top, view, over)) }));
      cases.push({
        doc, opts: o, sizes, page, model: { n: m.n, perRow: m.perRow, group: m.group, rowCount: m.rowCount, featureLanes: m.featureLanes, translationLanes: m.translationLanes, translations: m.translations, complement: m.complement },
        rows: rowList, bad, heights: { tops, total: h.total }, scrolls, pages: J(rows.pages(m, sizes, page)),
        codons: d.features.map(f => attempt(() => rows.codonsOf(d, f)))
      });
    }
    const clamp = [];
    for (const v of [-5, 0, 9, 10, 10.5, 59.4, 59.5, 60, 499.6, 500, 501, 1e9, 'Infinity', '-Infinity', 'NaN', -0.5, 15.5]) clamp.push({ v, expected: rows.clampPerRow(v === 'Infinity' ? Infinity : v === '-Infinity' ? -Infinity : v === 'NaN' ? NaN : v) });
    const windowRows = [];
    for (let i = 0; i < 30; i++) { const tops = [0]; for (let k = r.int(0, 20); k > 0; k--) tops.push(tops[tops.length - 1] + r.int(10, 60)); const top = r.int(-10, 700), view = r.int(0, 300), over = r.pick([undefined, 0, 1, 4]); windowRows.push({ tops, top, view, over, expected: J(rows.windowRows(tops, top, view, over)) }); }
    out('rows', { cases, clamp, windowRows });
  }

  // ════════════════ find ════════════════
  {
    const r = makeRng(606), cases = [];
    for (let i = 0; i < 90; i++) {
      const protein = r.rnd() < 0.15;
      const doc = { name: 'f', molecule: protein ? 'protein' : 'DNA', seq: protein ? r.randSeq(r.int(0, 120), 'ACDEFGHIKLMNPQRSTVWY*') : r.randSeq(r.int(0, 200), r.rnd() < 0.1 ? 'ACGTN' : 'ACGT'), circular: !protein && r.rnd() < 0.5, features: [] };
      const n = doc.seq.length;
      let q;
      const k = r.rnd();
      if (n > 4 && k < 0.5) { const a = r.int(0, n - 3), b = r.int(a + 2, Math.min(n, a + 14)); q = doc.seq.slice(a, b); if (doc.circular && r.rnd() < 0.3) q = doc.seq.slice(n - 3) + doc.seq.slice(0, 3); if (!protein && r.rnd() < 0.4) q = dna.reverseComplement(q); if (r.rnd() < 0.3 && q.length) { const p = r.int(0, q.length - 1); q = q.slice(0, p) + (protein ? 'X' : r.pick(['N', 'R', 'Y', 'A', 'C'])) + q.slice(p + 1); } }
      else if (k < 0.65) q = r.randSeq(r.int(0, 8), protein ? 'ACDEFGHIKLMNPQRSTVWYX' : 'ACGTRYSWKMBDHVNU');
      else if (k < 0.8) q = ' ' + r.randSeq(r.int(1, 6), 'acgt 12\nuU*xz') + ' ';
      else q = r.randSeq(r.int(1, 6), protein ? 'ACDE' : 'ACGT');
      const opts = r.pick([undefined, {}, { bothStrands: false }, { mismatches: 1 }, { mismatches: 2.7 }, { mismatches: -1 }, { mismatches: 100 }, { bothStrands: false, mismatches: 1 }]);
      cases.push({ doc, query: q, opts, expected: J(find.findAll(J(doc), q, opts)) });
    }
    const clean = [];
    for (let i = 0; i < 60; i++) { const raw = r.randSeq(r.int(0, 25), 'ACGTUacgtu xyz 12*\n-RYN\u00df'); for (const molecule of ['DNA', 'protein', undefined]) clean.push({ molecule, raw, expected: find.cleanQuery(molecule, raw) }); }
    out('find', { cases, clean });
  }

  // ════════════════ orfs ════════════════
  {
    const r = makeRng(707), cases = [];
    const stopless = n => { let s = ''; while (s.length < n * 3) { const c = r.randSeq(3); if (!['TAA', 'TAG', 'TGA'].includes(c)) s += c; } return s; };
    for (let i = 0; i < 60; i++) {
      let seq = r.randSeq(r.int(0, 60));
      for (let k = r.int(0, 3); k > 0; k--) { let orf = r.pick(['ATG', 'ATG', 'GTG']) + stopless(r.int(2, 40)) + r.pick(['TAA', 'TAG', 'TGA']); if (r.rnd() < 0.5) orf = dna.reverseComplement(orf); seq += orf + r.randSeq(r.int(0, 20)); }
      if (r.rnd() < 0.3) { const cut = r.int(0, seq.length); seq = seq.slice(cut) + seq.slice(0, cut); }
      const opts = r.pick([{ minCodons: 5 }, { minCodons: 1 }, { minCodons: 5, circular: true }, { minCodons: 3, starts: null }, { minCodons: 3, starts: ['ATG', 'GTG', 'TTG'], circular: true }, { minCodons: 5, strands: [1] }, { minCodons: 5, strands: [-1], circular: true }, { minCodons: 5, strands: [] }, {}, { circular: true }]);
      cases.push({ seq, opts, expected: J(orfs.findOrfs(seq, opts)) });
    }
    for (const seq of ['', 'A', 'ATG', 'ATGTAA', 'ATGTAAATGTAA']) for (const circular of [false, true]) cases.push({ seq, opts: { minCodons: 1, circular }, expected: J(orfs.findOrfs(seq, { minCodons: 1, circular })) });
    out('orfs', { cases });
  }

  // ════════════════ featuredetect ════════════════
  {
    const r = makeRng(808);
    const mutate = (s, k) => { let t = s.split(''); for (let i = 0; i < k; i++) { const p = r.int(0, t.length - 1); t[p] = r.pick('ACGT'.split('').filter(c => c !== t[p])); } return t.join(''); };
    const detect = [];
    const lib = featureLibrary.filter(e => e.seq.length >= 17);
    for (let i = 0; i < 40; i++) {
      const circular = r.rnd() < 0.5;
      let seq = r.randSeq(r.int(60, 2500));
      const planted = [];
      for (let k = r.int(0, 3); k > 0; k--) {
        const e = r.pick(lib.filter(x => x.seq.length < 1500));
        let piece = mutate(e.seq, r.pick([0, 0, 1, 2, 6]));
        if (r.rnd() < 0.5) piece = dna.reverseComplement(piece);
        const at = circular && r.rnd() < 0.3 ? seq.length - r.int(1, Math.min(piece.length - 1, seq.length - 1)) : r.int(0, seq.length);
        seq = (seq.slice(0, at) + piece + seq.slice(at)); planted.push(e.name);
        if (circular && at > seq.length - piece.length) seq = seq.slice(0, seq.length);
      }
      const features = [];
      if (r.rnd() < 0.5) { const e = r.pick(lib); features.push({ id: 1, type: e.type, name: e.name, strand: 1, locations: [{ from: 0, to: Math.min(seq.length, e.seq.length), strand: 1 }], qualifiers: {} }); }
      if (r.rnd() < 0.3 && seq.length > 40) features.push({ id: 2, type: 'CDS', name: 'x', strand: -1, locations: [{ from: seq.length - 10, to: 5, strand: -1 }], qualifiers: {} });
      const doc = { name: 'd', molecule: 'DNA', seq, circular, features };
      const opts = r.pick([undefined, {}, { minIdentity: 0.9 }, { minIdentity: 1 }, { minIdentity: 0.8 }]);
      const library = r.rnd() < 0.2 ? lib.slice(0, 6).concat([{ name: 'pal', type: 'misc_feature', seq: 'GAATTCGAATTCGAATTC' }, { name: 'short', type: 'misc_feature', seq: 'ACGT' }, { name: 'dup', type: lib[0].type, seq: lib[0].seq, source: 'mine' }]) : featureLibrary;
      detect.push({ doc, opts, library: library === featureLibrary ? null : library, expected: J(fd.detect(J(doc), library, opts)) });
    }
    const rev = {}; for (const [c, a] of Object.entries(dna.CODON)) (rev[a] = rev[a] || []).push(c);
    const backTranslate = aa => aa.split('').map(a => r.pick(rev[a] || rev.A)).join('');
    const proteins = [];
    const prots = proteinFeatures.filter(p => p.seq.length < 1100);
    for (let i = 0; i < 14; i++) {
      const P = r.pick(prots);
      let aa = P.seq;
      if (P.catalytic && r.rnd() < 0.7) { const sites = r.rnd() < 0.5 ? P.catalytic.sites : P.catalytic.sites.slice(0, 1); const arr = aa.split(''); for (const [pos] of sites) arr[pos - 1] = 'A'; aa = arr.join(''); }
      if (r.rnd() < 0.3) { const arr = aa.split(''); for (let k = 0; k < Math.floor(aa.length * 0.1); k++) arr[r.int(0, arr.length - 1)] = r.pick('ACDEFGHIKLMNPQRSTVWY'.split('')); aa = arr.join(''); }
      let gene = backTranslate(aa) + (r.rnd() < 0.7 ? 'TAA' : '');
      if (r.rnd() < 0.5) gene = dna.reverseComplement(gene);
      const circular = r.rnd() < 0.5;
      const seq = r.randSeq(r.int(0, 300)) + gene + r.randSeq(r.int(0, 300));
      const features = r.rnd() < 0.3 ? [{ id: 1, type: 'CDS', name: P.name, strand: 1, locations: [{ from: 10, to: seq.length - 10, strand: 1 }], qualifiers: {} }] : [];
      const doc = { name: 'p', molecule: 'DNA', seq, circular, features };
      const opts = r.pick([undefined, { minIdentity: 0.9 }, { minCoverage: 0.95 }]);
      const lib2 = r.rnd() < 0.5 ? null : proteinFeatures;
      proteins.push({ doc, opts, proteins: lib2 ? null : [P, proteinFeatures[4]], expected: J(fd.detectProteins(J(doc), lib2 || [P, proteinFeatures[4]], opts)) });
    }
    proteins.push({ doc: { name: 'rand', molecule: 'DNA', seq: r.randSeq(3000), circular: false, features: [] }, opts: undefined, proteins: null, expected: J(fd.detectProteins({ seq: 'x'.repeat(0) + '', molecule: 'DNA', features: [] }, [], undefined)) });
    proteins[proteins.length - 1].expected = J(fd.detectProteins(J(proteins[proteins.length - 1].doc), proteinFeatures));
    const tags = [];
    for (let i = 0; i < 40; i++) {
      const circular = r.rnd() < 0.5;
      let seq = r.randSeq(r.int(20, 300));
      for (let k = r.int(0, 3); k > 0; k--) { const t = r.pick(proteinTags); let piece = backTranslate(t.seq); if (r.rnd() < 0.5) piece = dna.reverseComplement(piece); const at = r.int(0, seq.length); seq = seq.slice(0, at) + piece + seq.slice(at); }
      if (circular && r.rnd() < 0.5) { const cut = r.int(0, seq.length); seq = seq.slice(cut) + seq.slice(0, cut); }
      const features = r.rnd() < 0.3 ? [{ id: 1, type: 'CDS', name: r.pick(['6xHis tag', 'other', 'FLAG']), strand: 1, locations: [{ from: 0, to: seq.length, strand: 1 }], qualifiers: {} }] : [];
      const doc = { name: 't', molecule: 'DNA', seq, circular, features };
      tags.push({ doc, tags: r.rnd() < 0.2 ? [{ name: 'AA', seq: 'AA' }, { name: 'M', seq: 'M' }] : null, expected: null });
      const use = tags[tags.length - 1].tags || proteinTags;
      tags[tags.length - 1].expected = J(fd.detectTags(J(doc), use));
    }
    const learn = [], merges = [], approx = [];
    for (let i = 0; i < 24; i++) {
      const docsL = [];
      for (let k = r.int(0, 3); k > 0; k--) docsL.push(randDoc(r, { n: r.int(30, 200), features: r.int(0, 5) }));
      if (r.rnd() < 0.3) docsL.push(randDoc(r, { protein: true, n: 40 }));
      const opts = r.pick([undefined, { minLength: 5 }, { minLength: 5, maxLength: 20 }]);
      learn.push({ docs: docsL, opts, expected: J(fd.learn(J(docsL), opts)) });
    }
    for (const g of smallGold.slice(0, 8)) learn.push({ docs: [g.doc], opts: { minLength: 6 }, expected: J(fd.learn([J(g.doc)], { minLength: 6 })) });
    for (let i = 0; i < 12; i++) { const a = r.randSeq(30), b = r.randSeq(30); const A = [{ name: 'a', type: 'x', seq: a }, { name: 'b', type: 'x', seq: b, source: 's' }], B = [{ name: 'a2', type: 'y', seq: dna.reverseComplement(a).toLowerCase() }, { name: 'c', type: 'x', seq: r.randSeq(25) }]; merges.push({ a: A, b: B, expected: J(fd.merge(A, B)) }); }
    for (let i = 0; i < 60; i++) { const L = r.int(17, 60), mis = r.int(0, 6); const pat = r.randSeq(L); let text = r.randSeq(r.int(L, 300)); const at = r.int(0, text.length - L); text = text.slice(0, at) + mutate(pat, r.int(0, mis)) + text.slice(at + L); approx.push({ text, pattern: pat, maxMis: mis, expected: Array.from(fd.approximate(text, pat, mis).entries()) }); }
    out('featuredetect', { detect, proteins, tags, learn, merges, approx });
  }

  // ════════════════ clip ════════════════
  {
    const r = makeRng(909), cases = [], places = [];
    const docs = [...goldDocs.filter(g => g.doc.seq.length < 3000).slice(0, 8).map(g => g.doc)];
    for (let i = 0; i < 35; i++) docs.push(randDoc(r, { n: r.int(6, 150), features: r.int(0, 7) }));
    for (const doc of docs) {
      const n = doc.seq.length;
      for (let k = 0; k < 3; k++) {
        let from = r.int(0, n), to = r.int(0, n);
        if (!(doc.circular && r.rnd() < 0.4) && to < from) [from, to] = [to, from];
        const reverse = r.rnd() < 0.4;
        const res = clip.extract(J(doc), { from, to }, { reverse });
        cases.push({ doc, from, to, reverse, expected: J(res) });
        if (res.features.length) places.push({ features: J(res.features), offset: r.int(0, 50), expected: J(clip.place(J(res.features), 0)) });
      }
    }
    for (const p of places) p.expected = J(clip.place(J(p.features), p.offset));
    out('clip', { cases, places, mime: clip.MIME });
  }

  // ════════════════ transfer ════════════════
  {
    const r = makeRng(1010), cases = [], alignments = [], seen = new Set();
    const orig = align.pairwise;
    align.pairwise = (a, b, o) => { const res = orig.call(align, a, b, o); const key = JSON.stringify([a, b, o.mode, o.molecule]); if (!seen.has(key)) { seen.add(key); alignments.push({ a, b, mode: o.mode, molecule: o.molecule, res: { a: res.a, b: res.b, identity: res.identity, aligned: res.aligned, score: res.score } }); } return res; };
    const stopless = n => { let s = ''; while (s.length < n * 3) { const c = r.randSeq(3); if (!['TAA', 'TAG', 'TGA'].includes(c)) s += c; } return s; };
    const mutateSeq = (s, k) => { let t = s; for (let i = 0; i < k && t.length > 10; i++) { const p = r.int(2, t.length - 3), m = r.int(0, 2); if (m === 0) t = t.slice(0, p) + r.pick('ACGT'.split('').filter(c => c !== t[p])) + t.slice(p + 1); else if (m === 1) t = t.slice(0, p) + t.slice(p + r.pick([1, 3])); else t = t.slice(0, p) + r.randSeq(r.pick([1, 3])) + t.slice(p); } return t; };
    const mkSource = () => {
      const lead = r.randSeq(r.int(10, 60)), body = 'ATG' + stopless(r.int(10, 40)) + r.pick(['TAA', 'TGA']), tail = r.randSeq(r.int(10, 60));
      const seq = lead + body + tail;
      const feats = [{ id: 1, type: 'CDS', name: 'orf', strand: 1, locations: [{ from: lead.length, to: lead.length + body.length, strand: 1 }], qualifiers: { translation: ['MK'], note: ['n'] }, color: '#123456' },
        { id: 2, type: 'promoter', name: 'prom', strand: -1, locations: [{ from: 2, to: lead.length - 2, strand: -1 }], qualifiers: {} }];
      if (r.rnd() < 0.4) feats.push({ id: 3, type: 'misc_feature', name: 'site', strand: 0, locations: [{ from: 5, to: 5, strand: 0, site: true }], qualifiers: {} });
      if (r.rnd() < 0.3) feats.push({ id: 4, type: 'source', name: 'src', strand: 0, locations: [{ from: 0, to: seq.length, strand: 0 }], qualifiers: {} });
      if (r.rnd() < 0.3) { const a = lead.length + 3, b = lead.length + body.length - 3, mid = Math.floor((a + b) / 2); feats.push({ id: 5, type: 'CDS', name: 'joined', strand: 1, locations: [{ from: a, to: mid, strand: 1 }, { from: mid + 3, to: b, strand: 1 }], qualifiers: {} }); }
      if (r.rnd() < 0.3) feats.push({ id: 6, type: 'CDS', name: 'rev', strand: -1, locations: [{ from: lead.length, to: lead.length + body.length, strand: -1 }], qualifiers: {} });
      return { name: 'src', molecule: 'DNA', seq, circular: r.rnd() < 0.3, features: feats };
    };
    for (let i = 0; i < 45; i++) {
      const src = mkSource();
      let t = src.seq;
      const k = r.rnd();
      if (k < 0.1) { /* identical */ }
      else if (k < 0.25) t = r.randSeq(r.int(5, 30)) + t;
      else if (k < 0.45) t = t.slice(r.int(0, 30), t.length - r.int(0, 30));
      else if (k < 0.6) t = mutateSeq(t, r.int(1, 4));
      else if (k < 0.7) t = r.randSeq(t.length);
      else t = mutateSeq(r.randSeq(r.int(0, 15)) + t + r.randSeq(r.int(0, 15)), r.int(0, 3));
      if (r.rnd() < 0.3) t = dna.reverseComplement(t);
      if (r.rnd() < 0.15) t = t.toLowerCase();
      const target = { name: 'tgt', molecule: 'DNA', seq: t, circular: r.rnd() < 0.2, features: [] };
      const opts = r.pick([undefined, {}, { minIdentity: 0.5 }, { mode: 'global' }, { minCoverage: 0.5 }, { maxGapShare: 0.01 }]);
      cases.push({ source: src, target, opts, expected: attempt(() => transfer.transfer(J(src), J(target), opts)) });
    }
    for (let i = 0; i < 8; i++) {
      const aa = 'M' + r.randSeq(r.int(20, 50), 'ACDEFGHIKLMNPQRSTVWY'), source = { name: 'p', molecule: 'protein', seq: aa, circular: false, features: [{ id: 1, type: 'domain', name: 'dom', strand: 1, locations: [{ from: 3, to: 15, strand: 1 }], qualifiers: {} }, { id: 2, type: 'site', name: 'ss', strand: 0, locations: [{ from: 4, to: 4, site: true, strand: 0 }], qualifiers: {} }] };
      const target = { name: 'q', molecule: 'protein', seq: mutateSeq(aa, r.int(0, 3)).slice(r.int(0, 5)), circular: false, features: [] };
      cases.push({ source, target, opts: undefined, expected: attempt(() => transfer.transfer(J(source), J(target))) });
    }
    const src0 = mkSource();
    cases.push({ source: src0, target: { name: 'x', molecule: 'protein', seq: 'MKV', features: [] }, opts: undefined, expected: attempt(() => transfer.transfer(J(src0), { name: 'x', molecule: 'protein', seq: 'MKV', features: [] })) });
    cases.push({ source: src0, target: { name: 'x', molecule: 'DNA', seq: '', features: [] }, opts: undefined, expected: attempt(() => transfer.transfer(J(src0), { name: 'x', molecule: 'DNA', seq: '', features: [] })) });
    // an annotation over the origin of a circular source, and a source with no annotations
    const wrap = { name: 'w', molecule: 'DNA', seq: 'ACGTACGTAAGGCCTTAACCGGTTAAGGCC', circular: true, features: [{ id: 1, type: 'gene', name: 'g', strand: 1, locations: [{ from: 26, to: 4, strand: 1 }], qualifiers: {} }] };
    cases.push({ source: wrap, target: { name: 't', molecule: 'DNA', seq: 'TT' + wrap.seq, circular: true, features: [] }, opts: undefined, expected: attempt(() => transfer.transfer(J(wrap), { name: 't', molecule: 'DNA', seq: 'TT' + wrap.seq, circular: true, features: [] })) });
    align.pairwise = orig;
    const adds = [];
    for (const c of cases) if (c.expected.ok) { for (const picks of [undefined, [0], [1, 2], []]) adds.push({ result: c.expected.ok, picks, expected: J(transfer.featuresToAdd(J(c.expected.ok), picks)) }); if (adds.length > 40) break; }
    const cols = [];
    for (let i = 0; i < 40; i++) { const a = r.randSeq(r.int(0, 20), 'ACGT-'), b = r.randSeq(a.length, 'ACGT-'); cols.push({ a, b, expected: transfer.columns(a, b) }); }
    out('transfer', { cases, alignments, adds, cols });
  }

  // ════════════════ session ════════════════
  {
    const r = makeRng(1111), cases = [], warnings = [];
    const names = ['alpha', 'beta', '', undefined, 'Zeta \u00e9\ud83d\ude00', 'q"uote', 'n\nl', 'gamma'];
    for (let i = 0; i < 45; i++) {
      const items = [];
      for (let k = r.int(0, 9); k > 0; k--) {
        const kind = r.pick(['doc', 'doc', 'doc', 'gel', 'tab', 'primers']);
        const it = { k: kind, name: r.pick(names) };
        if (kind === 'doc') { it.seq = r.randSeq(r.pick([0, 50, 300, 2000, 9000])); if (r.rnd() < 0.5) it.path = r.pick(['/a/b.gb', '', 'C:\\x.gb']); if (r.rnd() < 0.4) it.dirty = r.pick([true, false, 0, 1]); if (r.rnd() < 0.3) it.note = '\u2028\u00e9\ud83d\ude00\u0001'; }
        else it.state = { lanes: r.int(1, 8), label: 'x'.repeat(r.int(0, 40)) };
        items.push(J(it));
      }
      const cap = r.pick([undefined, undefined, 100, 1000, 3000, 6000, 12000, 1e9, 0]);
      const extra = r.pick([undefined, {}, { space: 'main' }, { active: 7, space: 's' }, { items: 5 }]);
      const popts = {}; if (cap !== undefined) popts.cap = cap; if (extra !== undefined) popts.extra = extra;
      const packed = session.pack(J(items), popts);
      const active = r.pick([-1, 0, 1, 2, 5, items.length - 1]);
      cases.push({ items, cap, extra, packed: J(packed), active, serialised: session.serialise(J(items), packed, active, extra), warning: session.warning(packed.dropped) });
    }
    for (const it of [{ k: 'doc' }, { k: 'doc', path: 'x' }, { k: 'doc', path: 'x', dirty: true }, { k: 'gel' }, { k: 'doc', path: '', dirty: false }]) warnings.push({ it, onlyCopy: session.onlyCopy(it) });
    const dropped = [[], [{ onlyCopy: false, name: 'a' }], [{ onlyCopy: true, name: 'a' }], [1, 2, 3, 4, 5].map(i => ({ onlyCopy: true, name: 'n' + i })), [{ onlyCopy: true, name: 'a' }, { onlyCopy: true, name: 'b' }]].map(d => ({ dropped: d, expected: session.warning(d) }));
    out('session', { cases, warnings, dropped });
  }

  // ════════════════ provenance ════════════════
  {
    const r = makeRng(1212);
    const mk = (name, seq, circular, extra) => formats.makeDoc(Object.assign({ name, seq, circular: !!circular, features: [] }, extra));
    const clean = (n, names) => { const E = enz.enzymesNamed(names); for (;;) { const t = r.randSeq(n); if (E.every(e => enz.findSites(t, true, e).length === 0)) return t; } };
    const L = clean(120, ['EcoRI', 'BamHI']), Rr = clean(120, ['EcoRI', 'BamHI']), stuffer = clean(60, ['EcoRI', 'BamHI']), X = clean(40, ['EcoRI', 'BamHI']), payload = clean(150, ['EcoRI', 'BamHI']), Y = clean(40, ['EcoRI', 'BamHI']);
    const vec = mk('vec', L + 'GAATTC' + stuffer + 'GGATCC' + Rr, true), ins = mk('ins', X + 'GAATTC' + payload + 'GGATCC' + Y, false);
    const executions = [];
    const rec = (method, docs, settings) => executions.push({ method, fps: docs.map(d => prov.fingerprint(d)), settings: settings === undefined ? null : J(settings), result: attempt(() => prov.execute(method, docs, settings)) });
    const fingerprints = [];
    for (const d of [mk('one', 'ACGTACGT', false), mk('two', 'acgtacgt', false), mk('one', 'ACGTACGT', true), mk('one', 'ACGTACGA', false), { name: 'p', molecule: 'protein', seq: 'mkv*', circular: false, features: [] }, { seq: '\u00e9a\ud83d\ude00', features: [] }, { molecule: 'DNA', seq: '', circular: true, features: [] }, mk('\u00fc n\u00e4me', 'AC', false)])
      fingerprints.push({ doc: J(d), fingerprint: prov.fingerprint(d), refs: [undefined, 'template', ''].map(role => J(prov.inputRef(d, role))), roles: [undefined, 'template', ''] });
    const runs = [], replays = [], describes = [];
    const t = r.randSeq(600);
    const specs = [
      { method: 'digest', inputs: [{ role: 'sequence', doc: vec }], settings: { enzymes: ['EcoRI', 'BamHI'], partial: false } },
      { method: 'digest', inputs: [{ role: 'sequence', doc: vec }], settings: { enzymes: ['EcoRI', 'BamHI', 'Nope'], partial: true } },
      { method: 'digest', inputs: [{ doc: ins }], settings: { enzymes: ['EcoRI'] } },
      { method: 'digest', inputs: [{ doc: mk('lin', L, false) }], settings: {} },
      { method: 'digest', inputs: [{ role: 'sequence', doc: vec }], settings: undefined },
      { method: 'pcr', inputs: [{ role: 'template', doc: mk('tmpl', t, false) }], settings: { primers: [{ name: 'F', seq: t.slice(100, 122) }, { name: 'R', seq: dna.reverseComplement(t.slice(400, 420)) }], minExact: 12, maxProduct: 20000, conditions: null } },
      { method: 'restriction', inputs: [{ role: 'vector', doc: vec }, { role: 'insert', doc: ins }], settings: { vector: { input: 0, enzymes: ['EcoRI', 'BamHI'], pick: null }, inserts: [{ input: 1, enzymes: ['EcoRI', 'BamHI'], pick: null }] } },
      { method: 'ends', inputs: [{ role: 'vector', doc: vec }, { role: 'insert', doc: mk('blunt', payload, false) }], settings: { vector: { input: 0, from: 10, to: 10 }, insert: { input: 1 }, mode: 'blunt' } },
      { method: 'overlap-primers', inputs: [{ role: 'a', doc: mk('a', clean(300, ['EcoRI']), false) }, { role: 'b', doc: mk('b', clean(300, ['EcoRI']), false) }], settings: { overlap: 30, conditions: null, pieces: [{ input: 0, from: 0, to: 300, flip: false, mode: 'pcr', name: 'a' }, { input: 1, from: 0, to: 300, flip: false, mode: 'pcr', name: 'b' }] } },
    ];
    { const ov1 = clean(200, ['EcoRI']), ov2 = clean(200, ['EcoRI']), sh1 = clean(24, ['EcoRI']), sh2 = clean(24, ['EcoRI']); const pa = mk('pa', sh1 + ov1 + sh2, false), pb = mk('pb', sh2 + ov2 + sh1, false); specs.push({ method: 'overlap-assemble', inputs: [{ role: 'a', doc: pa }, { role: 'b', doc: pb }], settings: { minOverlap: 20, pieces: [{ input: 0, from: 0, to: pa.seq.length, flip: false, name: 'pa' }, { input: 1, from: 0, to: pb.seq.length, flip: false, name: 'pb' }] } }); }
    specs.push({ method: 'nope', inputs: [], settings: {} });
    specs.push({ method: 'golden', inputs: [{ role: 'part', doc: vec }], settings: { enzyme: 'BsaI', parts: [{ input: 0 }] } });
    for (const spec of specs) for (const version of [undefined, '0.3.0']) {
      rec(spec.method, spec.inputs.map(i => i.doc), spec.settings);
      const res = attempt(() => prov.makeRun(spec, version === undefined ? undefined : { version }));
      runs.push({ spec: { method: spec.method, inputs: spec.inputs.map(i => ({ role: i.role, doc: J(i.doc) })), settings: J(spec.settings) }, version, expected: res });
      if (!res.ok) continue;
      const run = J(res.ok), docs = spec.inputs.map(i => i.doc);
      describes.push({ run, expected: prov.describe(run) });
      const tryReplay = (label, run2, docs2, env) => { for (const d of docs2 || []) void d; const found = docs2.filter(d => (run2 && run2.params && Array.isArray(run2.params.inputs) ? run2.params.inputs.some(i => i.sha256 === prov.fingerprint(d)) : false)); if (run2 && run2.params && Array.isArray(run2.params.inputs) && run2.params.inputs.every(i => found.some(d => prov.fingerprint(d) === i.sha256))) { const byFp = new Map(); for (const d of docs2) byFp.set(prov.fingerprint(d), d); rec(run2.params.method, run2.params.inputs.map(i => byFp.get(i.sha256)), run2.params.settings); } replays.push({ label, run: run2, docs: docs2.map(J), env, expected: J(prov.replay(run2, docs2, env)) }); };
      tryReplay('same', run, docs, { version: '0.3.0' });
      tryReplay('same, no env', run, docs, undefined);
      if (docs.length) tryReplay('first input missing', run, docs.slice(1), { version: '0.3.0' });
      if (docs.length) tryReplay('input edited', run, [mk(docs[0].name, docs[0].seq.slice(1), docs[0].circular)].concat(docs.slice(1)), { version: '0.3.0' });
      const forged = J(run); forged.result.outputs[0] && (forged.result.outputs[0].sha256 = '0'.repeat(64));
      tryReplay('forged output', forged, docs, { version: '0.4.0' });
      const forged2 = J(run); forged2.params.app.version = '0.1.0';
      tryReplay('other version', forged2, docs, { version: '0.3.0' });
      const tampered = J(run); if (tampered.params.settings && tampered.params.settings.enzymes) tampered.params.settings.enzymes = ['EcoRI'];
      tryReplay('tampered settings', tampered, docs, { version: '0.4.0' });
      const noApp = J(run); delete noApp.params.app;
      tryReplay('no app', noApp, docs, { version: '0.3.0' });
    }
    for (const [label, run] of [['null', null], ['no params', { tool: 'gel', params: { lanes: 3 }, result: {} }], ['other schema', { params: { schema: 2, method: 'pcr', inputs: [] }, result: { outputs: [] } }], ['unknown method', { params: { schema: 1, method: 'x', inputs: [] }, result: { outputs: [] } }], ['no outputs', { params: { schema: 1, method: 'digest', inputs: [] }, result: {} }], ['empty digest', { params: { schema: 1, method: 'digest', inputs: [], settings: {} }, result: { outputs: [] } }]]) {
      rec('digest', [], {});
      replays.push({ label, run, docs: [], env: { version: '1' }, expected: J(prov.replay(run, [], { version: '1' })) });
    }
    describes.push({ run: null, expected: prov.describe(null) }, { run: { tool: 'gel', params: { lanes: 3 }, result: { count: 2 } }, expected: prov.describe({ tool: 'gel', params: { lanes: 3 }, result: { count: 2 } }) }, { run: { params: { method: 'pcr', inputs: [{ name: 'a' }, { role: 'x' }, { name: 'b' }], app: { version: '1.2' } }, result: { count: 0 } }, expected: prov.describe({ params: { method: 'pcr', inputs: [{ name: 'a' }, { role: 'x' }, { name: 'b' }], app: { version: '1.2' } }, result: { count: 0 } }) });
    out('provenance', { fingerprints, runs, replays, describes, executions, methods: prov.METHODS, tools: prov.METHODS.map(m => [m, prov.toolFor(m)]), unknownTool: prov.toolFor('zzz') === null });
  }

  // ════════════════ inventory ════════════════
  {
    const r = makeRng(1313), cases = [], filters = [], sheets = [], csvs = [];
    const qrTable = [], symInfo = new Map();
    const encode = qr.encode, svgPath = qr.svgPath;
    qr.encode = (p, o) => { try { const s = encode.call(qr, p, o); symInfo.set(s, qrTable.length); qrTable.push({ payload: p, ecc: o.ecc, size: s.size }); return s; } catch (e) { qrTable.push({ payload: p, ecc: o.ecc, err: e.message }); throw e; } };
    qr.svgPath = (s, q) => { const p = svgPath.call(qr, s, q); qrTable[symInfo.get(s)].path = p; return p; };
    const uuids = ['0190a1b2-c3d4-7e5f-8a6b-1c2d3e4f5a6b', '0190A1B2-C3D4-7E5F-8A6B-1C2D3E4F5A6B', ' 0190a1b2-c3d4-7e5f-8a6b-1c2d3e4f5a6b ', 'not-a-uuid', '0190a1b2-c3d4-9e5f-8a6b-1c2d3e4f5a6b', '0190a1b2-c3d4-7e5f-7a6b-1c2d3e4f5a6b'];
    const nasty = ['=SUM(A1)', '-5', '+1.5', '@home', '\tTab', 'say "hi"', 'multi\nline', '1e5', '-', '-1.', 'plain', '\u00e9\ud83d\ude00 name', 'x'.repeat(60), '+', '-.5', '--1'];
    const docs = [];
    for (let i = 0; i < 20; i++) {
      const d = randDoc(r, { n: r.int(10, 80) });
      if (r.rnd() < 0.5) d.name = r.pick(nasty);
      if (r.rnd() < 0.5) { d.meta = d.meta || {}; d.meta.source = { qualifiers: {} }; if (r.rnd() < 0.7) d.meta.source.qualifiers.clonebio_id = [r.pick(uuids)]; if (r.rnd() < 0.6) d.meta.source.qualifiers.clonebio_location = [r.pick(['Freezer 2, box 4, B3', '=A1', 'Shelf'])]; if (r.rnd() < 0.1) d.meta.source.qualifiers.clonebio_location = 'bare string'; if (r.rnd() < 0.1) d.meta.source.qualifiers.clonebio_location = []; if (r.rnd() < 0.2) d.meta.source.qualifiers = {}; }
      if (r.rnd() < 0.3) { d.features.push({ id: 50, type: 'source', name: 'src', strand: 0, locations: [{ from: 0, to: d.seq.length, strand: 0 }], qualifiers: { clonebio_location: ['From the feature'], organism: ['x'] } }); }
      if (r.rnd() < 0.2) { d.meta = d.meta || {}; d.meta.definition = r.pick(['.', 'Def', '=cmd', '']); d.meta.comment = r.pick(['', 'A comment', '@x']); }
      if (r.rnd() < 0.2 && d.features[0]) { delete d.features[0].name; d.features[0].qualifiers = { gene: ['geneQ'] }; }
      if (r.rnd() < 0.2 && d.features[0]) { delete d.features[0].name; delete d.features[0].type; d.features[0].qualifiers = { product: ['prodQ'], label: ['L1'] }; }
      docs.push(d);
    }
    for (const g of smallGold.slice(0, 10)) docs.push(g.doc);
    docs.push({ name: 'prot', molecule: 'protein', seq: 'MKV', circular: false, features: [] });
    const entries = [];
    for (const doc of docs) {
      const meta = r.pick([undefined, {}, { file: 'a.gb' }, { rel: 'sub/b.gb' }, { file: 'a.gb', rel: 'sub/b.gb' }, { rel: '', file: 'c.gb' }]);
      const res = attempt(() => inventory.entry(J(doc), meta));
      cases.push({ doc, meta, expected: res });
      entries.push(res.ok);
    }
    cases.push({ doc: { name: 'bad' }, meta: undefined, expected: attempt(() => inventory.entry({ name: 'bad' })) }, { doc: { seq: 5 }, meta: undefined, expected: attempt(() => inventory.entry({ seq: 5 })) });
    for (let i = 0; i < 8; i++) { const q = r.pick([undefined, {}, { text: 'doc' }, { text: ' DOC1 ' }, { feature: 'cds' }, { feature: 'lac' }, { location: 'freezer' }, { text: 'a', feature: 'tag', location: 'box' }, { text: '=' }, { text: '\u00e9' }]); filters.push({ entries, query: q, expected: J(inventory.filter(J(entries), q)) }); }
    csvs.push({ entries, expected: inventory.toCsv(J(entries)) });
    for (let i = 0; i < 10; i++) { const sub = entries.filter(() => r.rnd() < 0.3); csvs.push({ entries: sub, expected: inventory.toCsv(J(sub)) }); }
    csvs.push({ entries: [], expected: inventory.toCsv([]) });
    const payloads = entries.map(e => inventory.labelPayload(e));
    for (let i = 0; i < 12; i++) {
      const sub = entries.filter(() => r.rnd() < 0.4);
      if (i === 3) sub.push({ file: 'long.gb', name: 'N'.repeat(3000), featureTypes: {}, featureNames: [], identifier: '', location: '' });
      if (i === 4) sub.push({ file: '', name: '', identifier: '', location: 'only a place', featureTypes: {}, featureNames: [] });
      const o = r.pick([undefined, {}, { columns: 2 }, { columns: 6, w: 30, h: 20 }, { ecc: 'H' }, { columns: 0 }, { w: 33.3, h: 24.1 }]);
      sheets.push({ entries: sub, opts: o, expected: J(inventory.toLabelSheet(J(sub), o)) });
    }
    qr.encode = encode; qr.svgPath = svgPath;
    out('inventory', { cases, filters, csvs, sheets, qr: qrTable, payloads, columns: inventory.CSV_COLUMNS, locationKey: inventory.LOCATION_KEY });
  }

  // ════════════════ idpatch ════════════════
  {
    const r = makeRng(1414);
    const L1 = b => b.toString('latin1');
    const inputs = [], cases = [];
    const addInput = (text, label) => { inputs.push({ label, bytes: text }); return inputs.length - 1; };
    const base = [];
    for (const f of goldFiles) { if (f === 'large-features.gb') continue; base.push({ f, buf: fs.readFileSync(path.join(goldDir, f)) }); }
    const large = fs.readFileSync(path.join(goldDir, 'large-features.gb'));
    const variants = (name, buf) => {
      const s = L1(buf), v = [{ label: name, s }];
      v.push({ label: name + ' crlf', s: s.replace(/\r?\n/g, '\r\n') }, { label: name + ' cr', s: s.replace(/\r?\n/g, '\r') }, { label: name + ' bom', s: '\xef\xbb\xbf' + s }, { label: name + ' no final newline', s: s.replace(/[\r\n]+$/, '') });
      return v;
    };
    const ids = ['0190a1b2-c3d4-7e5f-8a6b-1c2d3e4f5a6b', '0190A1B2-C3D4-7E5F-8A6B-1C2D3E4F5A6B', 'short', 'ID WITH SPACE'];
    const wants = [
      { id: ids[0] }, { id: ids[0], parent: ids[0].replace('0190', '0191') }, { id: ids[1] }, { id: ids[0], history: [{ at: '2026-11-12T10:00:00Z', label: 'Copied' }] },
      { id: ids[0], history: [{ at: '2026-11-12', label: 'Edited \u00e9' }] }, { id: ids[0], parent: 'p'.repeat(100), history: [{ at: 'x', label: 'word '.repeat(30) }] },
      { id: '' }, { id: ids[3], parent: ids[2] }, { id: ids[0], history: [{ at: 'a', label: 'one' }, { at: 'b', label: 'two' }] }
    ];
    const run = (idx, want) => cases.push({ input: idx, want, expected: (() => { try { const b = idpatch.patchRecordText(Buffer.from(inputs[idx].bytes, 'latin1'), J(want)); return b === null ? null : Buffer.from(b).toString('latin1'); } catch (e) { return { err: e.message }; } })() });
    for (const b of base) for (const v of variants(b.f, b.buf)) { const idx = addInput(v.s, v.label); for (const w of [wants[0], wants[1], wants[3], wants[r.int(0, wants.length - 1)]]) run(idx, w); }
    for (const v of variants('large-features.gb', large).slice(0, 2)) { const idx = addInput(v.s, v.label); run(idx, wants[0]); run(idx, wants[3]); }
    // files that already carry the identifier (in various spellings), patched again
    const stamped = [];
    for (const b of base.filter(b => /\.(gb|embl|gff3)$/.test(b.f))) {
      const res = idpatch.patchRecordText(new Uint8Array(b.buf), { id: ids[0], parent: ids[0].replace('0190', '0191'), history: [{ at: 't', label: 'l' }] });
      if (!res) continue;
      const s = L1(Buffer.from(res)), idx = addInput(s, b.f + ' stamped');
      stamped.push(idx);
      for (const w of [wants[0], wants[1], wants[2], { id: ids[0].replace('0190', '0192') }, wants[3], { id: ids[0], parent: 'other' }]) run(idx, w);
      const upper = s.replace(ids[0], ids[0].toUpperCase());
      run(addInput(upper, b.f + ' stamped upper'), wants[0]);
      const multi = s.replace(/\/clonebio_id="[^"]*"/, '/clonebio_id="a\n                     b"');
      run(addInput(multi, b.f + ' open value'), wants[0]);
    }
    // fuzz: line-level damage to a few files, text that is not a record at all
    const fuzzBase = base.filter(b => /\.(gb|embl|gff3)$/.test(b.f) && b.buf.length < 3000);
    for (let i = 0; i < 35; i++) {
      const b = r.pick(fuzzBase), ls = L1(b.buf).split('\n');
      for (let k = r.int(1, 3); k > 0; k--) { const p = r.int(0, ls.length - 1), m = r.int(0, 5); if (m === 0) ls.splice(p, 1); else if (m === 1) ls.splice(p, 0, ls[p]); else if (m === 2) ls[p] = ''; else if (m === 3) ls.splice(p, 0, r.pick(['     source          1..10', '                     /clonebio_id=', '                     /note="x', 'FT   source          1..9', 'FT                   /clonebio_id="x"', '##gff-version 3', '#  clonebio_id=abc ', 'LOCUS       X 10 bp', '##FASTA', '>s', 'x\ty\tregion\t1\t5\t.\t+\t.\tID=a;clonebio_id=zzz'])); else if (m === 4) ls[p] = ls[p].replace(/ /g, '\t'); else ls[p] = ls[p].slice(0, r.int(0, ls[p].length)); }
      const idx = addInput(ls.join(r.pick(['\n', '\n', '\r\n'])), 'fuzz' + i);
      run(idx, r.pick([wants[0], wants[1], wants[3], wants[5]]));
    }
    for (const junk of ['', 'hello', 'LOCUS', 'LOCUS       X  10 bp\nORIGIN\n//\n', 'ID   X; 10 BP.\nSQ   x\n//\n', '##gff-version 3\n', '##gff-version 3\n>a\n>b\n', '##gff-version 3\nchr\tsrc\tregion\t1\t10\t.\t+\t.\tID=chr;clonebio_id=OLD\n', '##gff-version 3\nchr\tsrc\tregion\t1\t10\t.\t+\t.\tID=chr;\n', '##gff-version 3\n# clonebio_id=old\n# clonebio_parent=oldp \nchr\tsrc\tregion\t1\t10\t.\t+\t.\tclonebio_id=OLD2;x=1\n', 'FH   Key\nFH\nID   X; SV 1; linear; DNA; 12 BP.\nSQ   x\n', 'ID   X; SV 1; linear; DNA; 12 BP.\nFH   Key             Location/Qualifiers\nFH\nSQ   Sequence 12 BP;\n//\n'])
      for (const w of [wants[0], wants[3]]) run(addInput(junk, 'junk'), w);
    out('idpatch', { inputs, cases });
  }
};
