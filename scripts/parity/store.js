// Parity fixtures for the store layer: app/js/store/*.js. Run by scripts/rust-parity-gen.js (or on its own: node scripts/parity/store.js).
// Writes crates/clonebio-store/tests/fixtures/parity-store-*.json, read by crates/clonebio-store/tests/parity_store.rs.
// The store modules are pure, so each case is { input, expected } where expected is what the JS gave (a value, or { err } for a throw).
'use strict';
const fs = require('node:fs');
const path = require('node:path');

function makeRngLocal(seed) {
  let s = seed | 0;
  const rnd = () => { s = (s + 0x6D2B79F5) | 0; let t = Math.imul(s ^ (s >>> 15), 1 | s); t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t; return ((t ^ (t >>> 14)) >>> 0) / 4294967296; };
  const int = (a, b) => a + Math.floor(rnd() * (b - a + 1));
  const pick = a => a[int(0, a.length - 1)];
  const randSeq = (n, al = 'ACGT') => Array.from({ length: n }, () => al[int(0, al.length - 1)]).join('');
  return { rnd, int, pick, randSeq };
}

module.exports = function (ctx) {
  const root = ctx.root;
  const makeRng = ctx.makeRng || makeRngLocal;
  const outDir = path.join(root, 'crates', 'clonebio-store', 'tests', 'fixtures');
  fs.mkdirSync(outDir, { recursive: true });
  const out = (name, obj) => fs.writeFileSync(path.join(outDir, 'parity-store-' + name + '.json'), JSON.stringify(obj));
  const S = n => require(path.join(root, 'app/js/store', n + '.js'));
  const core = n => require(path.join(root, 'app/js/core', n + '.js'));
  const J = v => (v === undefined ? undefined : JSON.parse(JSON.stringify(v)));
  const attempt = f => { try { const v = f(); return { ok: v === undefined ? null : J(v) }; } catch (e) { return { err: e.message }; } };
  const hex = (r, n) => Array.from({ length: n }, () => '0123456789abcdef'[r.int(0, 15)]).join('');
  const uuid = (r, ver) => hex(r, 8) + '-' + hex(r, 4) + '-' + (ver || 7) + hex(r, 3) + '-' + r.pick(['8', '9', 'a', 'b']) + hex(r, 3) + '-' + hex(r, 12);
  const counter = prefix => { let n = 0; const f = () => prefix + (++n); Object.defineProperty(f, 'used', { get: () => n }); return f; };

  // ── batcher and the draft scheduler: fake timers, a script of calls, and what the JS did ──
  function fakeTimers() {
    let id = 0; const fns = new Map(); const log = [];
    return {
      log, fns,
      setTimeout: (fn, ms) => { id++; fns.set(id, fn); log.push(['set', ms]); return id; },
      clearTimeout: i => { log.push(['clear', i === undefined ? null : i]); if (i) fns.delete(i); },
      fireLast: () => { const ids = [...fns.keys()]; if (!ids.length) return false; const id = Math.max(...ids), fn = fns.get(id); fns.delete(id); fn(); return true; }
    };
  }
  {
    const B = S('batcher'), r = makeRng(101), cases = [];
    for (let c = 0; c < 40; c++) {
      const opts = c % 4 === 0 ? {} : { delay: r.pick([0, 50, 300, 1000]), maxWait: r.pick([100, 500, 2000]), overflow: r.pick([2, 3, 10, 2000]) };
      const ops = []; let now = r.int(0, 5000);
      for (let k = r.int(1, 25); k > 0; k--) {
        now += r.pick([0, 1, 10, 100, 400, 1500, 3000]);
        const x = r.rnd();
        if (x < 0.55) ops.push({ op: 'add', item: 'p' + r.int(0, 6), now });
        else if (x < 0.7) ops.push({ op: 'addMany', items: Array.from({ length: r.int(0, 6) }, () => 'q' + r.int(0, 20)), now });
        else if (x < 0.8) ops.push({ op: 'flush', now });
        else if (x < 0.86) ops.push({ op: 'cancel', now });
        else ops.push({ op: 'fire', now });
      }
      const T = fakeTimers(); let cur = 0; const events = [];
      const b = B.createBatcher(Object.assign({ now: () => cur, setTimeout: T.setTimeout, clearTimeout: T.clearTimeout }, opts), batch => events.push(['batch', { items: [...batch.items], events: batch.events, overflow: batch.overflow }]));
      const trace = [];
      for (const o of ops) {
        cur = o.now; events.length = 0; T.log.length = 0;
        if (o.op === 'add') b.add(o.item); else if (o.op === 'addMany') b.addMany(o.items); else if (o.op === 'flush') b.flushNow(); else if (o.op === 'cancel') b.cancel(); else T.fireLast();
        trace.push({ timers: J(T.log), batches: J(events), pending: b.pending });
      }
      cases.push({ opts, ops, trace });
    }
    out('batcher', cases);
  }

  // ── diskstamp ──
  {
    const D = S('diskstamp'), r = makeRng(102), cases = [];
    const stamp = (size, mt, sha) => { const o = { size, mtimeMs: mt }; if (sha !== undefined) o.sha256 = sha; return o; };
    for (let i = 0; i < 100; i++) {
      const base = r.rnd() < 0.12 ? null : stamp(r.pick([0, 10, 4210]), r.pick([1731230000123.5, 1731230000000, 5]), r.pick(['aa', 'bb', undefined]));
      let now;
      const x = r.rnd();
      if (x < 0.1) now = null;
      else if (base && x < 0.4) now = stamp(base.size, base.mtimeMs, r.pick(['aa', 'bb', undefined, '']));
      else now = stamp(r.pick([0, 10, 4210]), r.pick([1731230000123.5, 1731230000000, 6]), r.pick(['aa', 'bb', undefined, '']));
      cases.push({ baseline: base, now, verdict: D.verdict(base, now), needsHash: D.needsHash(base, now) });
    }
    out('diskstamp', cases);
  }

  // ── folderdiff ──
  {
    const F = S('folderdiff'), r = makeRng(103), cases = [];
    const ent = (name, o) => Object.assign({ name, size: r.int(1, 5), mtimeMs: r.pick([100, 200, 300.5]), kind: r.pick(['file', 'file', 'dir']) }, o || {});
    for (let i = 0; i < 40; i++) {
      const names = Array.from({ length: r.int(0, 8) }, (_, k) => 'f' + k + r.pick(['.gb', '.fa', '']));
      const before = names.map(n => ent(n));
      const after = before.filter(() => r.rnd() < 0.8).map(e => (r.rnd() < 0.2 ? Object.assign({}, e, { size: e.size + 1 }) : r.rnd() < 0.1 ? Object.assign({}, e, { kind: 'dir' }) : Object.assign({}, e)));
      for (let k = r.int(0, 3); k > 0; k--) after.push(ent('new' + k));
      cases.push({ before, after, expected: F.diffDir(before, after) });
    }
    out('folderdiff-diff', cases);
    const rc = [];
    for (let i = 0; i < 70; i++) {
      const ids = ['A1', 'a1', 'B2', 'C3', undefined, undefined];
      const fps = ['fp1', 'fp2', 'fp3', undefined];
      const mk = (n, k) => { const e = { name: n + k }; const id = r.pick(ids), fp = r.pick(fps); if (id) e.id = id; if (fp) e.fp = fp; return e; };
      const removed = Array.from({ length: r.int(0, 5) }, (_, k) => mk('r', k)), added = Array.from({ length: r.int(0, 5) }, (_, k) => mk('a', k));
      rc.push({ removed, added, expected: F.matchRenames(removed, added) });
    }
    out('folderdiff-renames', rc);
  }

  // ── identity ──
  {
    const I = S('identity'), r = makeRng(104), cases = { resolve: [], plan: [], patch: [] };
    for (let i = 0; i < 70; i++) {
      const entries = Array.from({ length: r.int(0, 4) }, (_, k) => { const e = { key: 'k' + r.int(0, 3) + '/' + k }; const ft = r.pick([undefined, 0, 5, 9, 9]); if (ft !== undefined) e.ft = ft; return e; });
      const anchor = r.pick([null, undefined, { key: 'nope' }, entries.length ? { key: r.pick(entries).key } : { key: 'x' }, {}]);
      cases.resolve.push({ entries, anchor: anchor === undefined ? null : anchor, expected: I.resolveDuplicates(entries, anchor) });
    }
    for (let i = 0; i < 70; i++) {
      const o = { current: r.pick([undefined, null, { id: null, unreadable: false }, { id: 'cur-id', unreadable: false }, { id: null, unreadable: true }, { id: '', unreadable: true }]), remembered: r.pick([undefined, null, '', 'rem-id']), rememberedParent: r.pick([undefined, null, 'par']), decision: r.pick([undefined, 'new', 'keep']), name: r.pick([undefined, '', 'pUC19.gb']), nowIso: '2026-11-12T09:30:05.000Z' };
      const mint = counter('minted-');
      const exp = I.planId(Object.assign({}, o, { mint }));
      cases.plan.push({ input: o, expected: exp });
    }
    for (let m = 0; m < 32; m++) {
      const o = { dirty: !!(m & 1), ownFile: !!(m & 2), carries: !!(m & 4), sameFormat: !!(m & 8), multiRecord: !!(m & 16) };
      cases.patch.push({ input: o, expected: I.planPatchOrFull(o) });
    }
    out('identity', cases);
  }

  // ── indexcache ──
  {
    const X = S('indexcache'), r = makeRng(105), cases = [];
    for (let i = 0; i < 10; i++) {
      const entries = Array.from({ length: r.int(0, 4) }, (_, k) => { const e = { rel: 'plasmids/p' + r.int(0, 4) + '.gb', size: r.int(1, 9000), mtimeMs: r.pick([1731230000123.5, 1731230000000, 7]), fp: hex(r, 8), format: 'genbank', name: 'p' + k, len: r.int(1, 9999), mol: 'DNA', circ: r.rnd() < 0.5, id: uuid(r), def: r.pick(['', 'a "quoted" def', 'tab\there']) }; return e; });
      const meta = { device: 'dev12345', built: '2026-11-12T09:30:05.000Z' };
      const text = X.serialise(entries, meta);
      const variants = [text, text.replace('"dev12345"', '"other"'), text.replace('"schema":1', '"schema":2'), text.replace('"index"', '"idx"'), '', text.split('\n').slice(1).join('\n'), text + 'not json\n', text.replace(/"size":\d+/, '"size":"7"'), text.replace(/\n/g, '\r\n'), text + '\n\n{"rel":"z","size":1,"mtimeMs":2}\n', text.slice(0, Math.max(5, text.length >> 1))];
      const parsed = variants.map(v => { const m = X.parse(v, 'dev12345'); return m === null ? null : [...m.entries()]; });
      const stat = entries.length ? { size: entries[0].size, mtimeMs: entries[0].mtimeMs } : { size: 1, mtimeMs: 1 };
      cases.push({ entries, meta, text, variants, parsed, current: entries.length ? [X.isCurrent(entries[0], stat), X.isCurrent(entries[0], { size: stat.size + 1, mtimeMs: stat.mtimeMs }), X.isCurrent(undefined, stat)] : [], stat });
    }
    cases.push({ entries: [], meta: { device: undefined, built: undefined }, text: X.serialise([], {}), variants: [], parsed: [], current: [], stat: { size: 1, mtimeMs: 1 }, noMeta: true });
    out('indexcache', cases);
  }

  // ── versions ──
  {
    const V = S('versions'), r = makeRng(106), cases = { destructive: [], id: [], parse: [], prune: [], summary: [] };
    const feat = () => ({ type: r.pick(['CDS', 'gene', 'promoter', '']), name: r.pick(['a', 'b', 'lacZ', undefined]) });
    for (let i = 0; i < 110; i++) {
      const sa = r.randSeq(r.int(0, 400));
      let sb = sa;
      const x = r.rnd();
      if (x < 0.3) { const p = r.int(0, sa.length), n = r.int(0, 120); sb = sa.slice(0, p) + sa.slice(p + n); }
      else if (x < 0.5) { const p = r.int(0, sa.length), n = r.int(0, 80); sb = sa.slice(0, p) + r.randSeq(r.int(0, 60)) + sa.slice(p + n); }
      else if (x < 0.6) sb = sa + r.randSeq(r.int(1, 90));
      else if (x < 0.7 && sa.length) { const p = r.int(0, sa.length - 1); sb = sa.slice(0, p) + 'N' + sa.slice(p + 1); }
      const fa = Array.from({ length: r.int(0, 4) }, feat), fb = fa.filter(() => r.rnd() < 0.8);
      const pa = Array.from({ length: r.int(0, 3) }, (_, k) => ({ name: r.pick(['p1', 'p2', 'p3', undefined]) })), pb = pa.filter(() => r.rnd() < 0.8);
      const before = { seq: sa, features: fa, primers: pa }, after = { seq: sb, features: fb, primers: pb };
      if (r.rnd() < 0.1) delete before.primers;
      if (r.rnd() < 0.1) delete after.features;
      const opts = r.pick([undefined, {}, { minBases: 5 }, { fraction: 0.5 }, { minBases: 1000, fraction: 0.01 }]);
      cases.destructive.push({ before, after, opts: opts || null, expected: V.isDestructive(before, after, opts) });
    }
    const isos = ['2026-11-12T09:32:00.123Z', '2026-11-12T09:32:00Z', '2026-01-01T00:00:00.000Z', '1999-12-31T23:59:59.999Z', '2026-11-12', '2026-11-12T09:32Z', '2026-11-12T11:32:00.5+02:00', '2026-11-12T09:32:00.123456Z', 1731230000123, 0, '+012345-01-01T00:00:00Z', '0099-05-05T05:05:05.005Z', 'garbage', '', '2026-13-45T00:00:00Z', '2026-02-30T00:00:00Z', '2026-11-12T24:00:00Z', '2026-11-12T25:00:00Z', null, '2024-02-29T12:00:00Z', '2026-11-12T09:32:00.123+0100'];
    const shas = ['a'.repeat(64), '0123456789abcdef0123', '0123456789ab', '0123456789a', 'ABCDEF0123456789', 'xyz', '', 12345678901234];
    for (const t of isos) for (const s of [shas[0], shas[2], shas[3], shas[4], shas[7]]) cases.id.push({ iso: t, sha: typeof s === 'number' ? String(s) : s, expected: attempt(() => V.snapshotId(t, s)) });
    for (let i = 0; i < 5; i++) cases.id.push({ iso: new Date(r.int(0, 4e12)).toISOString(), sha: hex(r, r.int(12, 64)), expected: null });
    for (const c of cases.id) if (c.expected === null) c.expected = attempt(() => V.snapshotId(c.iso, c.sha));
    const ids = cases.id.filter(c => c.expected.ok).map(c => c.expected.ok);
    for (const id of ids.concat(['', 'x', ids[0] + 'z', ids[0].replace('T', 't'), '20261112T093200123Z-ABCDEF012345', '20261312T093200123Z-0123456789ab', '20261112T093200123Z-0123456789a'])) cases.parse.push({ id, expected: V.parseSnapshotId(id) });
    for (let i = 0; i < 20; i++) {
      const now = Date.UTC(2026, 10, 12), n = r.int(0, 60);
      const entries = Array.from({ length: n }, () => ({ id: V.snapshotId(new Date(now - r.int(0, 90) * 86400000 - r.int(0, 86400000)).toISOString(), hex(r, 12)) }));
      if (r.rnd() < 0.3) entries.push({ id: 'note.txt' }, { id: 'x' });
      const opts = r.pick([undefined, {}, { keepNewest: 2, max: 10, days: 7 }, { max: 3 }]);
      cases.prune.push({ entries, now, opts: opts || null, expected: V.planPrune(entries, now, opts) });
    }
    for (const d of [{}, { seq: 'ACGT' }, { seq: 'ACGT', features: [1, 2], name: 'x' }, { seq: '', name: '' }, { name: 'é𝄞' , seq: 'é𝄞'}]) cases.summary.push({ doc: d, expected: V.summarise(d) });
    out('versions', cases);
  }

  // ── seqcompare ──
  {
    const C = S('seqcompare'), r = makeRng(107), cases = { compare: [], describe: [] };
    const mkFeat = () => {
      const k = r.rnd(), s = r.int(0, 50), e = s + r.int(1, 30), f = { type: r.pick(['CDS', 'gene', 'promoter', 'misc_feature', undefined]) };
      if (k < 0.5) { f.start = s; f.end = e; f.strand = r.pick([1, -1, undefined, '-', 0]); }
      else f.locations = Array.from({ length: r.int(1, 3) }, () => ({ from: s + r.int(0, 3), to: e, strand: r.pick([1, -1, 0]) }));
      const l = r.rnd();
      if (l < 0.25) f.name = r.pick(['lacZ', 'amp', 'ori']); else if (l < 0.4) f.label = 'L1'; else if (l < 0.5) f.gene = 'g'; else if (l < 0.6) f.qualifiers = { product: ['prod'] };
      return f;
    };
    const docs = [];
    for (let i = 0; i < 80; i++) {
      const sa = r.randSeq(r.int(0, 80));
      const a = { name: r.pick(['a', 'b']), molecule: 'DNA', seq: sa, circular: r.rnd() < 0.5, features: Array.from({ length: r.int(0, 5) }, mkFeat), meta: r.pick([{}, { definition: 'd1' }, { definition: 'd2' }]) };
      const b = JSON.parse(JSON.stringify(a));
      const x = r.rnd();
      if (x < 0.15) b.seq = b.seq.toLowerCase(); else if (x < 0.3) b.seq = b.seq + 'A'; else if (x < 0.4 && b.seq.length) b.seq = b.seq.slice(0, 3) + 'T' + b.seq.slice(4); else if (x < 0.5) b.circular = !b.circular; else if (x < 0.65) b.features.pop(); else if (x < 0.75) b.features.push(mkFeat()); else if (x < 0.85) { b.name = 'zzz'; } else if (x < 0.9) b.meta = { definition: 'other' };
      if (r.rnd() < 0.05) delete a.features;
      docs.push([a, b]);
    }
    docs.push([null, { seq: 'ACGT' }], [{ seq: 'ACGT' }, undefined], [{}, {}]);
    for (const [a, b] of docs) {
      const cmp = C.compareDocs(a, b);
      cases.compare.push({ a: a === undefined ? null : a, b: b === undefined ? null : b, expected: cmp });
      const labels = r.pick([undefined, { a: 'A.gb', b: 'B.gb' }, { a: 'x' }, {}]);
      cases.describe.push({ cmp: J(cmp), labels: labels || null, expected: C.describe(cmp, labels) });
    }
    out('seqcompare', cases);
  }

  // ── drafts ──
  {
    const D = S('drafts'), F = core('formats'), r = makeRng(108), cases = { name: [], empty: [], stamp: [], recovery: [], sched: [] };
    const names = ['pUC19', '', undefined, 'a/b:c', 'CON', 'x'.repeat(100), '  .hidden  ', 'Lab: "Notebook" <1>?', 'é́clair', 'name.'];
    for (const n of names) for (const platform of ['darwin', 'win32', 'linux']) for (const rand of ['a1b2c3', '', undefined]) {
      const y = r.pick([2026, 999, 2031]), mo = r.int(0, 11), d = r.int(1, 28), h = r.int(0, 23), mi = r.int(0, 59);
      const dt = new Date(y, mo, d, h, mi);       // the fields are read back, so a local-time gap cannot make the two sides disagree
      cases.name.push({ name: n === undefined ? null : n, y: dt.getFullYear(), mo: dt.getMonth(), d: dt.getDate(), h: dt.getHours(), mi: dt.getMinutes(), rand: rand === undefined ? null : rand, platform, expected: D.draftName(n, dt, rand, platform) });
    }
    for (const doc of [null, undefined, {}, { seq: '' }, { seq: 'A' }, { seq: '', features: [] }, { features: [1] }, { primers: [1] }, { seq: '', features: [], primers: [] }, { seq: [] }, { seq: ['x'] }]) cases.empty.push({ doc: doc === undefined ? null : doc, expected: D.isEmptyDoc(doc) });
    for (let i = 0; i < 20; i++) {
      const meta = r.pick([{}, { history: [{ at: '2020-01-01T00:00:00Z', label: 'Edited' }] }, { history: [] }, { source: { qualifiers: { organism: ['E. coli'] } } }, { definition: 'x' }]);
      const doc = F.makeDoc({ name: 'p' + i, seq: r.randSeq(r.int(0, 30)), circular: r.rnd() < 0.5, meta });
      const id = uuid(r), parent = r.pick([undefined, uuid(r), '']);
      const st = D.stampNew(doc, id, '2026-11-12T09:30:05.000Z', parent);
      cases.stamp.push({ doc: J(doc), id, parent: parent === undefined ? null : parent, expected: J(st) });
    }
    const hs = [null, undefined, 'h1', 'h2', 'h3'];
    for (const disk of hs) for (const base of hs) for (const draft of hs) for (const styled of [undefined, 'h2']) cases.recovery.push({ facts: { diskHash: disk === undefined ? null : disk, baseHash: base === undefined ? null : base, draftHash: draft === undefined ? null : draft, draftStyledHash: styled === undefined ? null : styled }, expected: D.planRecovery({ diskHash: disk, baseHash: base, draftHash: draft, draftStyledHash: styled }) });
    for (let c = 0; c < 25; c++) {
      const opts = c % 3 === 0 ? {} : { delay: r.pick([100, 2000]), gap: r.pick([1000, 10000]), bigAfter: r.pick([100, 20e6]), bigGap: r.pick([5000, 60000]) };
      const T = fakeTimers(); let cur = 0; const written = [];
      const s = D.createScheduler(Object.assign({ now: () => cur, setTimeout: T.setTimeout, clearTimeout: T.clearTimeout }, opts), key => written.push(key));
      const ops = [], trace = []; let now = r.int(0, 1000);
      for (let k = r.int(1, 25); k > 0; k--) {
        now += r.pick([0, 50, 500, 2500, 9000, 30000]);
        const x = r.rnd();
        let o;
        if (x < 0.55) o = { op: 'touch', key: r.pick(['a', 'b', 'c']), size: r.pick([undefined, 0, 50, 5e7]), now }; else if (x < 0.7) o = { op: 'cancel', key: r.pick(['a', 'b', 'c']), now }; else if (x < 0.8) o = { op: 'flushAll', now }; else o = { op: 'fire', now };
        ops.push(Object.assign({}, o, { size: o.size === undefined ? null : o.size }));
        cur = now; written.length = 0; T.log.length = 0;
        // the fired timer's key: the last timer set belongs to some key; the JS closure knows it, so fire by asking the fake for it
        if (o.op === 'touch') s.touch(o.key, o.size); else if (o.op === 'cancel') s.cancel(o.key); else if (o.op === 'flushAll') s.flushAll(); else { /* fire handled below */ T.fireLast(); }
        trace.push({ timers: J(T.log), written: J(written), pending: s.pending() });
      }
      cases.sched.push({ opts, ops, trace });
    }
    out('drafts', cases);
  }

  // ── conflictnames ──
  {
    const C = S('conflictnames'), r = makeRng(109), cases = { classify: [], find: [], describe: [] };
    const stems = ['pUC19', 'pET-28a', 'x', 'a b', 'Lab (old)', 'É', 'e\u0301', 'pET-28a-LAB1', 'x-DESKTOP-ABC123', 'vec-A1-B2-C3'];
    const exts = ['.gb', '.fa', '', '.tar.gz', '.GB', '.'];
    const suffixes = ['', '', ' (conflicted copy)', " (Ann's conflicted copy 2026-11-01)", ' (Conflicted Copy)', ' (conflicted copy) (x)', ' (a (conflicted copy))', '.sync-conflict-20261101-120000-ABCDEFG', '.sync-conflict-20261101-120000', '.sync-conflict-2026-bad', '.sync-conflict-20261101-120000-abcdefg',
      ' - Copy', ' copy', ' copy 2', ' Copy (3)', ' - copy 1234', ' COPY', ' - Copy (12)', ' (1)', ' (22)', ' (1234)', ' (a)', ' ()', '-DESKTOP-ABC123', '-LAB1', '-PC', '-A-B-C-D', '-ABC1-DEF2', '-ABCDEFG-HIJ'];
    const mk = () => r.pick(stems) + r.pick(suffixes) + r.pick(exts);
    const fixed = ['x (conflicted copy).gb', 'x (Ann\'s conflicted copy 2026-11-01).gb', 'x.sync-conflict-20261101-120000-ABCDEFG.gb', 'x-DESKTOP-ABC123.gb', 'x (1).gb', 'x (2).gb', 'x - Copy.gb', 'x copy.gb', 'x copy 2.gb', 'pUC (2).gb', 'pET-28a-LAB1.gb', 'a\nb (1).gb', '', ' (1)', '(1)', '.gb', ' copy', 'ünïcode (1).gb', 'x (1).gb.bak', 'x (1) .gb'];
    const names = fixed.concat(Array.from({ length: 220 }, mk));
    for (const n of names) cases.classify.push({ name: n, expected: C.classify(n) });
    for (const n of [null, undefined, 5]) cases.classify.push({ name: n === undefined ? null : n, skipRust: true, expected: C.classify(n) });
    for (let i = 0; i < 60; i++) {
      const base = Array.from({ length: r.int(1, 4) }, () => r.pick(stems) + r.pick(['.gb', '.fa', '']));
      const list = base.slice();
      for (const b of base) for (let k = r.int(0, 2); k > 0; k--) { const m = /^(.+?)(\.[^./\\]+)?$/.exec(b); list.push(m[1] + r.pick(suffixes) + (m[2] || '')); }
      for (let k = r.int(0, 3); k > 0; k--) list.push(mk());
      if (r.rnd() < 0.2) list.push(list[0]);
      if (r.rnd() < 0.2) list.push(list[0].toUpperCase());
      if (r.rnd() < 0.1) list.push(5, null);
      const found = C.findConflicts(list);
      cases.find.push({ names: list, expected: [...found.entries()] });
    }
    // the whole-folder case of the real test: many ordinary names and two real findings
    const big = Array.from({ length: 300 }, (_, i) => 'seq' + i + '.gb'); big.push('seq5 (conflicted copy).gb', 'seq6.sync-conflict-20261101-120000-ABCDEFG.gb');
    cases.find.push({ names: big, expected: [...C.findConflicts(big).entries()] });
    for (const k of ['conflicted-copy', 'sync-conflict', 'device-suffix', 'numbered', 'copy', 'other']) for (const o of [null, 'x.gb', '']) cases.describe.push({ kind: k, original: o, expected: C.describe(k, o || undefined) });
    out('conflictnames', cases);
  }

  // ── crashreport ──
  {
    const C = S('crashreport'), r = makeRng(110), cases = { scrub: [], build: [], names: [] };
    const SEQ = 'ATGGCTAGCTAGCTAGGATCGATCGATCGTAGCTAGCTAGCATCG', PROTEIN = 'MKTAYIAKQRQISFVKSHFSRQLEERLGLIEVQAPILSRVGDGTQDNLSGAEKAVQVKVKALPDAQFEVV';
    const frags = ['Bad sequence ' + SEQ + ' at 12', 'Bad protein ' + PROTEIN, 'ORIGIN\n        1 atggctagct agctaggatc gatcgatcgt\n       31 agctagctag catcg', 'tiles: atggctagct agctaggatc gatcgatcgt agc', 'lower ' + SEQ.toLowerCase(), 'RNA ' + SEQ.replace(/T/g, 'U'),
      "ENOENT: no such file or directory, open '/Users/jsmith/Lab Notebook/Project X/pUC19.gb' and 'C:\\Users\\jsmith\\Desktop\\gel.tif' and '\\\\server\\share\\x.fa'", '    at open (file:///Users/jsmith/code/a.js:3:4)', '    at f (/Applications/CloneBio.app/Contents/Resources/app/electron/main.js:10:5)',
      "Cannot read properties of undefined (reading 'length')", 'C:\\Users\\jsmith\\a.b.c', '/Users/jsmith', '/a', '//x//y', 'see /usr/lib/x.so.1 and ./rel/path', 'http://example.com/a/b', 'x:/y/z', '"/with space/a b.gb"', '`C:\\q r\\s.fa`', "'/unterminated", 'ATGC ATGCAT GCATGCAT', 'ATGCATGC ATGCATGC ATGCATGC', 'ATGCATGC ATGCATGC ATGCATGC.', 'ATGCATGC ATGCATGC ATGCATGCx', 'xATGCATGC ATGCATGC ATGCATGC', 'ATGCATGC ATGCATGCA ATGCATGC ATGCATGC', 'ATGCATGCATGCATGCATGCA', 'ATGCATGCATGCATGCATGC', 'MKTAYIAKQRQISFVKSHFSRQLEERLGLIEmktay', 'mktayiakqrqisfvkshfsrqleerlglievqapil', 'ACDEFGHIKLMNPQRSTVWY*ACDEFGHIKLMNPQRSTVWY*', '  12 acgt tgca\n 12 acgtacgt tg\n12 abcdefghijk lm\n3 a b  \n3 a b c\t\n', '1 a b c', '5 abcdefghij abcdefghij\r\n6 ab cd', 'jsmith', 'js', 'Users/jsmith/x', '~', '', 'plain words only', 'tab\there', 'ünï \u00e9 text', 'file://x file:///y'];
    const sc = [{}, { appRoot: '/Applications/CloneBio.app/Contents/Resources/app', home: '/Users/jsmith' }, { appRoot: '/Applications/CloneBio.app/Contents/Resources/app/', home: '/Users/jsmith/' }, { appRoot: 'C:\\Program Files\\CloneBio\\resources\\app', home: 'C:\\Users\\jsmith' }, { home: '/' }, { home: '' }];
    for (const f of frags) for (const o of sc) cases.scrub.push({ text: f, opts: o, expected: C.scrub(f, o) });
    for (let i = 0; i < 80; i++) {
      const t = Array.from({ length: r.int(1, 5) }, () => r.pick(frags)).join(r.pick([' ', '\n', ' | ', '']));
      const o = r.pick(sc);
      cases.scrub.push({ text: t, opts: o, expected: C.scrub(t, o) });
    }
    for (let i = 0; i < 50; i++) {   // random text from a small alphabet that provokes every pattern
      const al = ['A', 'C', 'G', 'T', 'N', 'a', 'c', ' ', ' ', '\n', '1', '2', '/', '\\', ':', '.', "'", '"', 'x', 'M', 'K', '*', 'C', '-'];
      const t = Array.from({ length: r.int(0, 140) }, () => r.pick(al)).join('');
      cases.scrub.push({ text: t, opts: {}, expected: C.scrub(t, {}) });
    }
    const base = { time: Date.UTC(2026, 10, 12, 9, 30, 5), app: { version: '0.3.0', packaged: true }, versions: { electron: '44.9.2', chrome: '140', node: '22' }, platform: { os: 'darwin', arch: 'arm64', release: '27.2.0' }, scrub: { appRoot: '/Applications/CloneBio.app/Contents/Resources/app', home: '/Users/jsmith' } };
    const builds = [];
    for (const m of frags.slice(0, 12)) builds.push(Object.assign({ kind: 'page-error', message: m, stack: 'Error: ' + m + '\n    at x (app.js:1:1)', detail: m }, base));
    builds.push(Object.assign({ kind: 'uncaught-exception', message: 'm'.repeat(700), stack: Array.from({ length: 60 }, (_, i) => 'at frame' + i + ' ' + 'z'.repeat(400)).join('\n') }, base));
    builds.push(Object.assign({ kind: 'nonsense', message: '' }, base), Object.assign({}, base, { kind: 'renderer-gone' }), { time: 0 }, { time: 1.9e12 + 0.7 }, { time: -86400000 * 366 * 2000 }, { time: 253402300800000 }, { time: 8.64e15 }, { time: 8.64e15 + 1 }, { kind: 'child-gone' }, {},
      Object.assign({}, base, { app: { version: '', packaged: false, portable: true }, platform: { os: 'win32' }, versions: {}, detail: 'd'.repeat(600), message: 'é'.repeat(600) }), Object.assign({}, base, { stack: '\n\n   \n', message: 'a\u0001b\u007fc\u000bd' }), Object.assign({}, base, { stack: '   ' }), Object.assign({}, base, { time: Date.UTC(5, 0, 1) }));
    for (const q of builds) {
      const exp = attempt(() => C.build(q));
      cases.build.push({ q: J(q), expected: exp });
    }
    const nm = ['crash-20261112-093005-uncaught-exception.txt', 'crash-20261112-093005-x.txt', 'crash-20261112-093005-.txt', 'crash-2026112-093005-a.txt', 'crash-20261112-093005-A.txt', 'crash-20261112-093005-a-b.txt', 'crash-20261112-093005-a.txt.bak', 'x', '', 'crash-20261112-09300-a.txt', 'crash-20261112-093005-a-.txt'];
    for (const n of nm) cases.names.push({ name: n, expected: C.isReportName(n) });
    out('crashreport', cases);
  }

  // ── devicestate ──
  {
    const D = S('devicestate'), r = makeRng(111), cases = { device: [], settings: [], space: [], tab: [], pin: [], defaults: null };
    const mintFor = () => counter('id');
    cases.defaults = { device: D.defaultDevice({ mintId: mintFor() }), settings: D.defaultSettings() };
    const space = () => {
      const z = {}; if (r.rnd() < 0.9) z.name = r.pick(['Bench', 'Cloning', '', 5]);
      if (r.rnd() < 0.7) z.id = r.pick(['s1', 's2', '', 7]);
      const c = r.rnd(); if (c < 0.4) z.color = r.pick(['hsl(10 50% 50%)', '', 3]); else if (c < 0.7) z.hue = r.pick([10, 172.5, '5', 0]);
      if (r.rnd() < 0.8) z.folders = r.pick([[{ rootId: 'r1', path: 'a' }, { path: '' }, { rootId: 'r2' }, 'x', { path: 'b', extra: 1 }], [], 'nope', null]);
      if (r.rnd() < 0.2) z.future = { k: [1, 2] };
      return z;
    };
    const tab = () => r.pick([{ kind: 'doc', path: '/a.gb' }, { kind: 'gel', name: 'g' }, { kind: 'bogus' }, 'str', null, { kind: 'cellcount', extra: 1 }, [], { kind: 'alignment' }]);
    const pin = () => r.pick(['/a.gb', 'name:foo', '', { path: 'p' }, { seqId: 's' }, { path: 5 }, {}, 5, null, ['x']]);
    const dev = () => {
      const d = { kind: 'device-state', schema: r.pick([1, 1, 1, 1, 0, -1, 2, 5, 1.5, '1', null]) };
      if (r.rnd() < 0.8) d.deviceId = r.pick(['dev1', '', 5]);
      if (r.rnd() < 0.85) d.spaces = r.pick([Array.from({ length: r.int(0, 3) }, space), Array.from({ length: r.int(1, 2) }, space), 'x', {}]);
      if (r.rnd() < 0.7) d.activeSpace = r.pick(['s1', 's2', 'zz', null, 7]);
      if (r.rnd() < 0.85) d.tabs = r.pick([Array.from({ length: r.int(0, 4) }, tab), 'no']);
      if (r.rnd() < 0.8) d.activeTab = r.pick([-1, 0, 1, 2, 9, 1.5, '0', null]);
      if (r.rnd() < 0.8) d.pins = r.pick([Array.from({ length: r.int(0, 4) }, pin), 'x', {}]);
      if (r.rnd() < 0.7) d.window = r.pick([{ layout: 'a', dockH: 3 }, {}, [], 'w', null]);
      if (r.rnd() < 0.2) d.futureField = { a: 1 };
      return d;
    };
    const raws = [null, undefined, 5, 'x', [], {}, { kind: 'settings', schema: 1 }, { kind: 'device-state' }, { kind: 'unreadable' }];
    for (let i = 0; i < 100; i++) raws.push(dev());
    for (const raw of raws) {
      const m = mintFor();
      const res = D.loadDevice(raw, { mintId: m });
      cases.device.push({ raw: raw === undefined ? null : raw, expected: res, text: res.state && typeof res.state === 'object' ? D.stringify(res.state) : null, used: m.used });
    }
    const set = () => {
      const s = { kind: 'settings', schema: r.pick([1, 1, 1, 2, 0, null, 1.5]) };
      for (const k of ['settings', 'pcrConditions', 'cellcount', 'ui']) if (r.rnd() < 0.7) s[k] = r.pick([{ a: 1 }, {}, [], null, 'x']);
      if (r.rnd() < 0.2) s.extra = [1];
      return s;
    };
    const sraws = [null, undefined, 5, [], { kind: 'device-state', schema: 1 }, { kind: 'settings' }];
    for (let i = 0; i < 40; i++) sraws.push(set());
    for (const raw of sraws) { const res = D.loadSettings(raw, { mintId: mintFor() }); cases.settings.push({ raw: raw === undefined ? null : raw, expected: res, text: D.stringify(res.state) }); }
    for (let i = 0; i < 60; i++) { const z = space(), m = mintFor(); cases.space.push({ z, expected: D.cleanSpace(z, { mintId: m }), used: m.used }); }
    for (let i = 0; i < 30; i++) { const t = tab(), p = pin(); cases.tab.push({ t, expected: D.cleanTab(t) }); cases.pin.push({ p, expected: D.cleanPin(p) }); }
    // text of every shape: nested empties, strings that need escapes
    cases.strings = [{ a: [], b: {}, c: [1, [2, []], { d: {} }], e: 'é"\\\n\t\u0001', f: null, g: 1.5, h: [true, false] }, { k: 'x' }, []].map(v => ({ v, text: D.stringify(v) }));
    out('devicestate', cases);
  }

  // ── legacy keys and plan ──
  const legacyCases = { parse: [], build: [], plan: [] };
  {
    const LK = S('legacy-keys'), LP = S('legacy-plan'), rules = core('pathrules'), sha = core('sha256').sha256Hex, r = makeRng(112);
    const hash = t => sha(t), sanitise = n => rules.sanitiseName(n, { platform: 'linux' });
    const j = JSON.stringify;
    const docItem = (name, extra) => Object.assign({ k: 'doc', name, path: r.pick([null, '/lab/' + name + '.gb', '/lab/' + name + '.gb']), space: r.pick([undefined, 's1', 's2', 'zz']), dirty: r.rnd() < 0.3, doc: { name, seq: r.randSeq(r.int(0, 30)), circular: false, features: Array.from({ length: r.int(0, 3) }, () => ({ type: r.pick(['CDS', 'primer_bind']) })) } }, extra);
    const genKeys = () => {
      const k = {};
      const x = r.rnd();
      if (r.rnd() < 0.85) k['clonebio.spaces'] = r.pick([j([{ id: 's1', name: 'Bench', hue: 172 }, { id: 's2', name: 'Cloning', color: 'hsl(1 2% 3%)' }]), j([{ id: 's1', name: 'Bench', hue: 12.5 }, { id: '', name: 'x' }, { name: 'y', id: 'q' }, 5]), '{"a":1}', 'null', '[', j([]), j([{ id: 's1', name: 'Same' }, { id: 's1', name: 'Same2' }])]);
      if (r.rnd() < 0.5) k['clonebio.pinned'] = r.pick([j(['/a.gb', 'name:Doc A', '', 5, 'name:Missing']), '[', j('x'), j([])]);
      if (r.rnd() < 0.9) {
        const items = Array.from({ length: r.int(0, 6) }, (_, i) => r.pick([docItem('Doc ' + r.int(1, 3)), docItem('Same'), docItem('Same'), { k: 'gel', name: 'Gel ' + i, space: r.pick([undefined, 's1', 's2']) }, { k: 'cellcount', name: r.pick([undefined, 'CC']) }, { k: 'nope' }, 5, { k: 'doc', name: 'bad', doc: { seq: 5 } }, { k: 'doc' }, { k: 'cloning' }]));
        k['clonebio.session'] = r.pick([j({ items, active: r.int(-1, 5), activeSpace: r.pick([undefined, 's1', 's2', 'zz']) }), j({ items }), '{"items":5}', '[', j({ items: [], active: 1.5 }), j(null)]);
        if (x < 0.1) k['clonebio.session'] = j({ items: [docItem('Doc 1', { path: '/lab/Doc 1.gb', dirty: false })], active: 0 });
      }
      if (r.rnd() < 0.5) k['clonebio.setting.askBeforeEditing'] = r.pick(['true', 'false', '5', '{"a":1}', 'oops']);
      if (r.rnd() < 0.3) k['clonebio.setting.' + r.pick(['x', 'a.b', '', 'bad\nkey'])] = '"v"';
      if (r.rnd() < 0.3) k['clonebio.pcrConditions'] = r.pick(['{"na":50}', '[1]', 'x', '{}']);
      if (r.rnd() < 0.3) k['clonebio.cellcount'] = r.pick(['{"st":{"a":1},"conc":{"b":2}}', '{"v":2,"st":{"a":1},"conc":{"b":2}}', '{"v":2,"st":5}', '[]', 'zz', '{"v":2.0,"conc":{"x":1}}']);
      for (const n of ['mapAbove', 'spaced', 'layout', 'split']) if (r.rnd() < 0.4) k['clonebio.' + n] = r.pick(['1', '0', 'left', '60/40', '']);
      if (r.rnd() < 0.4) k['clonebio.dockH'] = r.pick(['180', '0x10', ' 12 ', 'abc', '1e3', '-5', '', '   ', 'Infinity', '12.5', '0b11', '1_0']);
      if (r.rnd() < 0.4) k['clonebio.sidebar'] = r.pick(['true', 'false', '1', '"x"', 'zz']);
      if (r.rnd() < 0.5) k['clonebio.theme'] = r.pick(['system', 'light', 'dark', 'blue', '"dark"']);
      if (r.rnd() < 0.3) k['clonebio.clean'] = r.pick(['1731230000000', 'x', '0', '']);
      if (r.rnd() < 0.2) k['other.key'] = 'ignored';
      if (r.rnd() < 0.1) k['clonebio.nothing'] = null;
      return k;
    };
    const keysList = [{}, { 'clonebio.theme': 'dark' }, { 'other': 'x' }];
    for (let i = 0; i < 60; i++) keysList.push(genKeys());
    for (const keys of keysList) {
      const parsed = LK.parse(keys);
      legacyCases.parse.push({ keys, expected: parsed });
      const bk = (keep) => { const m = counter('n'); const b = LK.buildState(parsed, { mintId: m }, keep ? { keepIds: true } : undefined); return { device: b.device, settings: b.settings, spaceIds: [...b.spaceIds.entries()], used: m.used }; };
      legacyCases.build.push({ parsed: J(parsed), fresh: bk(false), keep: bk(true) });
      // the plan
      const paths = LP.needsInspection(parsed);
      const insp = new Map();
      for (const p of paths) {
        const item = parsed.session.items.find(it => it.path === p);
        const st = LP.docStats(item.doc, hash);
        insp.set(p, r.pick([null, null, Object.assign({}, st), Object.assign({}, st), Object.assign({}, st, { features: st.features + 1 }), Object.assign({}, st, { seqHash: 'other' }), Object.assign({}, st, { primers: st.primers + 1 })]));
      }
      const ctx = { hash, sanitise };
      const planned = LP.plan(parsed, insp, ctx);
      const files = new Map();
      for (const it of planned.items) if (it.action === 'recover' && r.rnd() < 0.85) files.set(it.index, '/rec/' + it.target);
      const rr = r.pick([null, { rootId: 'root1', path: '/data/Recovered' }]);
      const m = counter('b'); const built = LP.buildState(parsed, planned, files, { mintId: m, recoveredRoot: rr });
      legacyCases.plan.push({
        parsed: J(parsed), inspections: [...insp.entries()], needs: paths, plan: J(planned), files: [...files.entries()], recoveredRoot: rr,
        history: planned.items.filter(it => it.action === 'recover').map(it => LP.historyText(it.item, it.reason, '12 Nov 2026')),
        built: J({ device: built.device, settings: built.settings, recoveries: built.recoveries, report: built.report, spaceIds: [...built.spaceIds.entries()], recoveredSpace: built.recoveredSpace }), used: m.used
      });
    }
    out('legacy-keys', { parse: legacyCases.parse, build: legacyCases.build });
    out('legacy-plan', legacyCases.plan);
  }

  // ── sidecar ──
  {
    const SC = S('sidecar'), r = makeRng(114), cases = { canonical: [], parse: [], validate: [], read: [], make: [], owner: [], names: [], report: [], bytes: [], consts: null };
    const iso = () => '2026-11-' + String(r.int(10, 28)) + 'T09:31:12.' + String(r.int(100, 999)) + 'Z';
    const rv = (d) => {
      const x = r.rnd();
      if (d > 3 || x < 0.35) return r.pick([null, true, false, 0, 1, -7, 1.5, 0.1, 1e-7, 123456, 'plain', 'é"\\\n\t\u0001\u007f', '', '😀', '￿', 4503599627370496]);
      if (x < 0.6) return Array.from({ length: r.int(0, 3) }, () => rv(d + 1));
      const o = {}; for (let k = r.int(0, 4); k > 0; k--) o[r.pick(['b', 'a', 'c', '10', '2', '😀', '￿', 'é', 'Z', 'a b', '', 'ab'])] = rv(d + 1); return o;
    };
    for (let i = 0; i < 40; i++) { const v = rv(0); cases.canonical.push({ v, expected: SC.canonical(v) }); }
    cases.canonical.push({ v: { b: [], a: {}, c: [1, { z: 1, y: 2 }] }, expected: SC.canonical({ b: [], a: {}, c: [1, { z: 1, y: 2 }] }) });
    // hostile and valid text
    const texts = ['{"a":1,"a":2}', '{"__proto__":{"x":1}}', '{"constructor":1}', '{"prototype":1}', '{"a":"\\q"}', '{"a":1} x', '['.repeat(40) + ']'.repeat(40), '['.repeat(32) + ']'.repeat(32), '['.repeat(33) + ']'.repeat(33), '{"a":01}', '{"a"}', '', '   ', '{"a":[1,2,{"b":null}],"c":"\\u00e9\\n"}', '{"a":1,}', '[1,]', '[1 2]', '{"a" 1}', '{a:1}', '"x', '"a\u0001"', '"\\u12"', '"\\u12zz"', '-', '-0', '01', '1.', '1.5e', '1e5', '1E+5', '-1.5e-3', 'true', 'truex', 'nul', 'null', '  [ 1 , 2 ]  ', '{"a":{"b":{"c":[]}}}', '"\\/"', '"\\ud83d\\ude00"', '123456789012345678901234567890', '1' + '0'.repeat(45), '[1]\n', '\t{}\r\n', '{"k":"v"}}', '{"a":tru}', '[null,true,false]', '{"é":1}'];
    for (let i = 0; i < 20; i++) { const t = SC.canonical(rv(0)); texts.push(t, t.slice(0, r.int(0, t.length)), t.slice(0, 3) + r.pick(['"', ',', '}', ' ', '\\']) + t.slice(3)); }
    for (const t of texts) cases.parse.push({ text: t, expected: attempt(() => SC.parseStrict(t)) });
    // records
    const A = () => uuid(r, r.pick([7, 7, 4, 1]));
    const owner = () => r.rnd() < 0.5 ? { id: A() } : { path: r.pick(['seq/a.fa', 'a.fa', '../x.fa', '', 'a\\b']), sha256: hex(r, 64) };
    const steps = () => Array.from({ length: r.int(0, 3) }, (_, i) => ({ id: i + 1, kind: 'edit', label: 'Insert', at: 1731230000000 + i, selBefore: [0, 0], selAfter: [1, 1], patch: { seq: r.pick([null, { at: 0, del: '', ins: 'A' }]), set: r.pick([{}, { name: ['a', 'b'] }]) } }));
    const base = k => {
      const o = { kind: k, schema: 1, id: A() };
      if (k === 'attachment') Object.assign(o, { owner: owner(), label: 'Gel', fileName: 'gel.png', mime: 'image/png', size: r.int(0, 5000), sha256: hex(r, 64), created: iso() });
      else if (k === 'note') Object.assign(o, { owner: owner(), label: 'L', text: 'hello', created: iso(), modified: iso() });
      else if (k === 'run') Object.assign(o, { tool: r.pick(['gel', 'pcr']), inputs: [{ id: A(), sha256: hex(r, 64) }, { id: A() }], params: { a: 1 }, result: { ok: true }, attachments: [A()], created: iso() });
      else if (k === 'version') Object.assign(o, { owner: owner(), name: 'v1', note: 'n', format: 'genbank', size: 10, sha256: hex(r, 64), length: 5, features: 2, created: iso() });
      else if (k === 'history') Object.assign(o, { owner: owner(), ops: steps(), at: 0, seqSha256: hex(r, 64), created: iso(), modified: iso() });
      else Object.assign(o, { lastRelPath: 'seq/a.fa', lastSha256: hex(r, 64), label: 'p', firstSeen: iso() });
      if (k === 'history') o.at = r.int(0, o.ops.length);
      return o;
    };
    const bads = [undefined, null, 5, -1, '', 'x', [], {}, 'x'.repeat(300), 1.5, true, '2026-11-10', 'g'.repeat(64)];
    const pb = () => { const b = r.pick(bads); return b === undefined ? undefined : J(b); };
    const mutate = o => {
      const keys = Object.keys(o); const k = r.pick(keys); const b = pb();
      if (b === undefined) delete o[k]; else o[k] = b;
      if (o.owner && typeof o.owner === 'object' && r.rnd() < 0.3) { const x = pb(); if (x === undefined) delete o.owner[r.pick(Object.keys(o.owner))]; else o.owner[r.pick(['id', 'path', 'sha256'])] = x; }
      if (Array.isArray(o.ops) && r.rnd() < 0.3 && o.ops.length && o.ops[0] && typeof o.ops[0] === 'object') { const s = o.ops[0]; const kk = r.pick(['id', 'label', 'kind', 'at', 'patch']); const y = pb(); if (y === undefined) delete s[kk]; else s[kk] = y; if (r.rnd() < 0.4) s.patch = r.pick([{ seq: undefined, set: {} }, { seq: null, set: { seq: [1, 2] } }, { seq: null, set: { 'a-b': [1, 2] } }, { seq: null, set: { ok: [1] } }, { seq: { at: -1, del: '', ins: '' }, set: {} }, { seq: null, set: {}, extra: 1 }]); }
      return o;
    };
    for (let i = 0; i < 100; i++) {
      const kind = r.pick(SC.KINDS);
      let o = base(kind); const m = r.rnd();
      if (m < 0.5) o = mutate(o); else if (m < 0.55) o.kind = r.pick(['zzz', 5, undefined]); else if (m < 0.6) o.schema = r.pick([2, 3, 0, 1.5]);
      const txt = r.rnd() < 0.9 ? SC.canonical(o) : JSON.stringify(o);
      const want = r.pick([undefined, kind, kind, 'note', 'attachment']);
      cases.validate.push({ record: J(o), expected: SC.validate(o) });
      cases.read.push({ text: txt, kind: want === undefined ? null : want, expected: SC.readRecord(txt, want) });
    }
    cases.read.push({ text: '', kind: null, expected: SC.readRecord('x'.repeat(SC.LIMITS.record + 1)), big: true });
    cases.validate.push({ record: null, expected: SC.validate(null) }, { record: [], expected: SC.validate([]) }, { record: 5, expected: SC.validate(5) });
    // new records
    const fieldSets = [{ id: 'i1', owner: { id: 'o' }, label: 'L', fileName: 'f', mime: 'm', size: 3, sha256: 'h', created: 'c' }, { id: 'i1', owner: { id: 'o' }, label: 'L', text: 't', created: 'c' }, { id: 'i1', owner: { id: 'o' }, label: 'L', text: 't', created: 'c', modified: 'm2' },
      { id: 'i1', owner: {}, name: 'n', note: '', format: '', size: 1, sha256: 'h', length: 0, features: null, created: 'c' }, { id: 'i1', owner: {}, name: 'n', note: 'x', format: 'embl', size: 1, sha256: 'h', length: 5, features: 3, created: 'c' }, { id: 'i1', owner: {}, ops: [], at: 0, created: 'c' }, { id: 'i1', owner: {}, ops: [], at: 0, seqSha256: 'q', created: 'c', modified: 'z' },
      { id: 'i1', tool: 'gel', created: 'c' }, { id: 'i1', tool: 'gel', inputs: [1], params: { a: 1 }, result: { b: 2 }, attachments: ['x'], created: 'c' }, { id: 'i1', lastRelPath: 'a', lastSha256: 'h', label: 'l', firstSeen: 'f' }, {}];
    for (const f of fieldSets) cases.make.push({ f, expected: { attachment: SC.newAttachment(f), note: SC.newNote(f), version: SC.newVersion(f), history: SC.newHistory(f), run: SC.newRun(f), anchor: SC.newAnchor(f) } });
    // owners
    const ow = [{ id: 'AbC' }, { id: 'abc' }, { id: 'x' }, { path: 'a.fa', sha256: 'h' }, { path: 'a.fa', sha256: 'other' }, { id: null }, {}, null, 5, [], { sha256: 5 }];
    const whos = [{ id: 'abc' }, { id: 'ABC' }, { id: null, sha256: 'h' }, { sha256: 'h' }, { id: 'x', sha256: 'h' }, { id: '', sha256: 'h' }, null, undefined, {}, { id: 0 }];
    for (const o of ow) for (const w of whos) cases.owner.push({ owner: o, who: w === undefined ? null : w, expected: SC.ownerMatches(o, w) });
    const A1 = uuid(r, 7);
    for (const n of [A1 + '.json', A1.toUpperCase() + '.json', A1 + '.JSON', 'x (conflicted copy).json', A1, A1 + '.json.bak', '', uuid(r, 9) + '.json', uuid(r, 4) + '.json', A1.replace('-', '_') + '.json', A1 + '\n.json']) cases.names.push({ name: n, expected: SC.isRecordName(n) });
    cases.consts = { readme: SC.README_TEXT, gitignore: SC.GITIGNORE_TEXT, rel: SC.recordRel('note', A1), objSha: 'ab' + hex(r, 62), obj: null, info: SC.sidecarInfo({ sidecarId: 'sid', created: 'c', space: { a: 1 } }), info2: SC.sidecarInfo({ sidecarId: 'sid', created: 'c' }), A1 };
    // reports
    for (let i = 0; i < 25; i++) {
      const live = [A(), A()];
      const recs = Array.from({ length: r.int(0, 8) }, () => {
        const k = r.pick(SC.KINDS); const rec = base(k);
        if (rec.owner && rec.owner.id && r.rnd() < 0.5) rec.owner.id = r.pick(live);
        if (k === 'anchor' && r.rnd() < 0.5) rec.id = r.pick(live);
        if (r.rnd() < 0.1) rec.newer = true;
        if (r.rnd() < 0.1) rec.kind = 'weird';
        return { record: rec, file: 'records/' + k + '/' + rec.id + '.json' };
      });
      const facts = { records: recs, strays: Array.from({ length: r.int(0, 5) }, (_, k) => 'stray' + k), problems: Array.from({ length: r.int(0, 8) }, (_, k) => ({ file: 'f' + k, text: 'bad ' + k })), objects: r.pick([undefined, { count: 0, bytes: 0 }, { count: 1, bytes: 1500 }, { count: 4, bytes: 3 * 1048576 + 7 }]), missingObjects: Array.from({ length: r.int(0, 3) }, () => hex(r, 64)) };
      if (r.rnd() < 0.1) delete facts.strays; if (r.rnd() < 0.1) delete facts.problems; if (r.rnd() < 0.1) delete facts.missingObjects;
      const withLive = r.rnd() < 0.8;
      const rep = SC.buildReport(Object.assign({}, facts, withLive ? { isLive: o => !!o.id && live.includes(o.id) } : {}));
      cases.report.push({ facts: J(facts), live: withLive ? live : null, expected: rep });
    }
    for (const b of [0, 1, 1023, 1024, 1025, 1280, 1331, 1536, 5120, 10240, 262144, 1048575, 1048576, 1310720, 1572864, 5e8, 123456789, 2.5 * 1048576 + 51]) cases.bytes.push({ b, expected: SC.bytesText(b) });
    cases.consts.obj = SC.objectRel(cases.consts.objSha);
    out('sidecar', cases);
  }
  // ── library-store.js: the module attaches itself to `self`, so it is run in a sandbox with fake timers and a stub state store ──
  {
    const vm = require('node:vm'), r = makeRng(115), cases = [];
    const src = fs.readFileSync(path.join(root, 'app/js/library-store.js'), 'utf8');
    const DEFAULTS = { na: 50, primerConc: 500, mg: 1.5, dntp: 0.2 };
    const keys = ['layout', 'split', 'dockH', 'sidebar', 'mapAbove', 'spaced', 'clonebio.layout', 'clonebio.mapAbove', 'clonebio.theme', 'other', 'clonebio.sidebar'];
    const vals = [1, 'x', true, null, { a: 1 }, [1, 2], 0, ''];
    for (let c = 0; c < 25; c++) {
      const log = []; let id = 0; const fns = new Map();
      const sandboxTimers = { setTimeout: (fn, ms) => { id++; fns.set(id, fn); log.push(['set', ms]); return id; }, clearTimeout: i => { log.push(['clear', i ? i : null]); if (i) fns.delete(i); } };
      const DS = S('devicestate');
      const self = { CloneBio: { primers: { DEFAULT_CONDITIONS: DEFAULTS }, store: { devicestate: DS } } };
      vm.runInContext(src, vm.createContext(Object.assign({ self }, sandboxTimers)));
      const L = self.CloneBio.libraryStore;
      const mode = r.pick(['store', 'store', 'nostore', 'sync']);
      const saves = [], syncs = [], ro = { device: r.rnd() < 0.2, settings: r.rnd() < 0.2 };
      const failSync = r.rnd() < 0.2;
      const device = DS.defaultDevice({ mintId: counter('d') }), settings = DS.defaultSettings();
      if (r.rnd() < 0.3) { settings.settings.a = 1; settings.ui.mapAbove = '1'; device.window.layout = 'wide'; }
      const useState = mode !== 'nostore' || r.rnd() < 0.5;
      const init = { hasStore: mode !== 'nostore', hasSync: mode === 'sync', state: useState };
      let changed = 0;
      L.onChange(() => { changed++; });
      const store = { readOnly: ro, saveSettings: async s => { saves.push(['saveSettings', J(s)]); }, saveDevice: async s => { saves.push(['saveDevice', J(s)]); } };
      const initOpts = {}; if (mode !== 'nostore') initOpts.store = store; if (useState) { initOpts.device = device; initOpts.settings = settings; } if (mode === 'sync') initOpts.sync = (n, t) => { syncs.push([n, t]); if (failSync) throw new Error('nope'); };
      const ops = [];
      const doInit = r.rnd() < 0.9;
      if (doInit) L.init(initOpts);
      const trace = [];
      const initDevice = J(device), initSettings = J(settings);
      const n = r.int(3, 16);
      const run = (async () => {
        for (let k = 0; k < n; k++) {
          const x = r.rnd(); let o, ret;
          log.length = 0; saves.length = 0; syncs.length = 0;
          if (x < 0.15) { o = { op: 'setSetting', k: r.pick(['a', 'b', 'askBeforeEditing']), v: r.pick(vals) }; L.setSetting(o.k, o.v); }
          else if (x < 0.25) { o = { op: 'getSetting', k: r.pick(['a', 'b', 'zz']), v: r.pick(vals) }; ret = L.getSetting(o.k, o.v); }
          else if (x < 0.32) { o = { op: 'setConditions', v: r.pick([{ na: 60 }, {}, { mg: 2, extra: 'x' }]) }; L.setConditions(o.v); }
          else if (x < 0.4) { o = { op: 'getConditions' }; ret = L.getConditions(); }
          else if (x < 0.45) { o = { op: 'setCellcount', v: r.pick([{ v: 2, st: {} }, {}, { z: 1 }]) }; L.setCellcount(o.v); }
          else if (x < 0.5) { o = { op: 'getCellcount' }; ret = L.getCellcount(); }
          else if (x < 0.65) { o = { op: 'localSet', k: r.pick(keys), v: r.pick(vals) }; L.local.set(o.k, o.v); }
          else if (x < 0.75) { o = { op: 'localGet', k: r.pick(keys), v: r.pick(vals) }; ret = L.local.get(o.k, o.v); }
          else if (x < 0.8) { o = { op: 'touchDevice' }; L.touchDevice(); }
          else if (x < 0.85) { o = { op: 'touchSettings' }; L.touchSettings(); }
          else if (x < 0.9) { o = { op: 'flush' }; await L.flush(); }
          else if (x < 0.95) { o = { op: 'flushSync' }; L.flushSync(); }
          else { o = { op: 'fire' }; const ids = [...fns.keys()]; if (ids.length) { const i = Math.max(...ids), fn = fns.get(i); fns.delete(i); fn(); await new Promise(res => setTimeout(res, 0)); } }
          ops.push(o);
          trace.push({ ret: ret === undefined ? null : J(ret), timers: J(log), saves: J(saves), syncs: J(syncs), changed });
        }
      })();
      cases.push({ init, doInit, ro, failSync, device: initDevice, settings: initSettings, ops, trace, run, final: () => ({ device: J(device), settings: J(settings) }) });
    }
    Promise.all(cases.map(c => c.run)).then(() => { for (const c of cases) { delete c.run; c.final = c.final(); } out('librarystore', cases); });
  }

  // ── statestore: scripted runs against in-memory files that record every call (asynchronous in the JS, so the fixture lands a moment later) ──
  {
    const SS = S('statestore'), DS = S('devicestate'), r = makeRng(113), cases = [];
    const j = JSON.stringify;
    for (let c = 0; c < 30; c++) {
      const files = new Map(), calls = [];
      const init = r.pick(['empty', 'good', 'badjson', 'newer', 'odd']);
      const goodDev = DS.stringify(Object.assign(DS.defaultDevice({ mintId: counter('d') }), { tabs: [{ kind: 'gel', name: 'g' }], activeTab: 0 })), goodSet = DS.stringify(Object.assign(DS.defaultSettings(), { settings: { a: 1 } }));
      if (init === 'good') { files.set('device-state.json', goodDev); files.set('settings.json', goodSet); for (let n = 1; n <= r.int(0, 5); n++) files.set('settings.' + n + '.json', '{"old":' + n + '}'); }
      else if (init === 'badjson') { files.set('device-state.json', '{bad'); files.set('settings.json', r.pick(['', 'x', goodSet])); }
      else if (init === 'newer') { files.set('device-state.json', j({ kind: 'device-state', schema: 9, extra: 1 })); files.set('settings.json', j({ kind: 'settings', schema: 9 })); }
      else if (init === 'odd') { files.set('device-state.json', r.pick(['null', '[]', '{"kind":"x"}', '5'])); files.set('settings.json', r.pick(['null', '{"kind":"settings","schema":0}', '{"kind":"device-state"}'])); }
      const startInit = Object.fromEntries(files);
      const ops = [];
      for (let k = r.int(1, 10); k > 0; k--) {
        const x = r.rnd();
        ops.push(x < 0.25 ? { op: 'saveDevice', state: r.pick([null, { kind: 'device-state', schema: 1, x: r.int(0, 9) }]), now: r.int(0, 5) * 400000 }
          : x < 0.7 ? { op: 'saveSettings', state: r.pick([null, { kind: 'settings', schema: 1, settings: { v: r.int(0, 3) }, pcrConditions: {}, cellcount: {}, ui: {} }]), now: r.int(0, 5) * 400000 }
            : { op: 'reload', state: null, now: 0 });
      }
      const failing = r.pick([[], [], ['settings.2.json'], ['settings.json'], ['device-state.json'], ['settings.1.json', 'device-state.bad.json']]);
      cases.push({ init: startInit, files, calls, failing, ops });
    }
    Promise.all(cases.map(async c => {
      const f = {
        read: async n => { c.calls.push(['read', n]); return c.files.has(n) ? c.files.get(n) : null; },
        write: async (n, t) => { c.calls.push(['write', n, t]); if (c.failing.includes(n)) throw new Error('disk full: ' + n); c.files.set(n, t); }
      };
      let nowV = 0; const ids = counter('sid-'); const probs = [], trace = [];
      const st = SS.create(f, { ids: { next: ids }, now: () => nowV, onProblem: t => probs.push(t) });
      const tryIt = async fn => { try { const v = await fn(); return { ok: J(v) }; } catch (e) { return { err: e.message }; } };
      trace.push({ op: 'load', result: await tryIt(() => st.load()), problems: probs.splice(0), calls: J(c.calls.splice(0)) });
      for (const o of c.ops) {
        nowV = o.now;
        const res = o.op === 'saveDevice' ? await tryIt(() => st.saveDevice(o.state || undefined)) : o.op === 'saveSettings' ? await tryIt(() => st.saveSettings(o.state || undefined)) : await tryIt(() => st.load());
        trace.push({ op: o.op, result: res, problems: probs.splice(0), calls: J(c.calls.splice(0)) });
      }
      return { init: c.init, failing: c.failing, ops: c.ops, trace, final: Object.fromEntries(c.files) };
    })).then(res => out('statestore', res));
  }
};

if (require.main === module) { module.exports({ root: path.join(__dirname, '..', '..') }); console.log('wrote store fixtures'); }
