// Wave 1 spec 01 (F3): the operation log. Undo, redo and jumping to a step are derived from records of what each edit changed.
const test = require('node:test');
const assert = require('node:assert');
const oplog = require('../app/js/core/oplog.js');
const edit = require('../app/js/core/edit.js');
const fmt = require('../app/js/core/formats.js');

const feat = (name, from, to) => ({ type: 'misc_feature', name, strand: 1, locations: [{ from, to, strand: 1 }], qualifiers: { label: [name] } });
const make = (seq, features, extra) => fmt.makeDoc(Object.assign({ name: 't', seq, circular: false, features }, extra));
let clockNow = 1000;
const clock = () => (clockNow += 10);

// a small deterministic generator (the property helpers are not needed here)
function rng(seed) { let s = seed >>> 0; return () => { s = (Math.imul(s, 1664525) + 1013904223) >>> 0; return s / 4294967296; }; }

test('R-1 a patch holds the change in both directions and rebuilds either document', () => {
  const a = make('AAAACCCCGGGG', [feat('f', 4, 8)]);
  const b = edit.insert(a, 6, 'TT');
  const p = oplog.makePatch(a, b);
  assert.deepStrictEqual(p.seq, { at: 6, del: '', ins: 'TT' });
  assert.ok(oplog.deepEqual(oplog.applyPatch(a, p), b));
  assert.ok(oplog.deepEqual(oplog.applyPatch(b, p, true), a));
  assert.deepStrictEqual(oplog.makePatch(a, a), { seq: null, set: {} });
});

test('R-1 a patch does not apply to a document it was not made for', () => {
  const a = make('AAAACCCC', []), b = edit.remove(a, 2, 5);
  const p = oplog.makePatch(a, b);
  assert.throws(() => oplog.applyPatch(make('TTTTTTTT', []), p), /does not fit/);
  const q = oplog.makePatch(a, Object.assign({}, a, { name: 'other' }));
  assert.throws(() => oplog.applyPatch(Object.assign({}, a, { name: 'third' }), q), /does not fit/);
});

test('R-2 every commit appends one operation record, with a kind, a label, a time and both selections', () => {
  const d0 = make('ACGTACGT', [feat('f', 2, 4)]);
  const h = edit.createHistory(d0, { from: 0, to: 0 });
  const d1 = edit.insert(d0, 4, 'GG');
  h.commit(d1, { from: 6, to: 6 }, { from: 4, to: 4 }, 'Inserted 2 bp');
  const d2 = Object.assign({}, d1, { features: d1.features.concat([feat('g', 0, 3)]) });
  h.commit(d2, null, null, 'Added g');
  const ops = h.ops();
  assert.strictEqual(ops.length, 2);
  assert.deepStrictEqual(ops.map(o => [o.kind, o.label]), [['sequence', 'Inserted 2 bp'], ['annotations', 'Added g']]);
  assert.deepStrictEqual(ops[0].selBefore, { from: 4, to: 4 });
  assert.deepStrictEqual(ops[0].selAfter, { from: 6, to: 6 });
  assert.ok(Number.isFinite(ops[0].at));
  assert.deepStrictEqual(h.events().map(e => e.t), ['op', 'op']);
});

test('R-3 undo and redo are worked out from the log: with every held document forgotten they still give the same documents', () => {
  const d0 = make('ACGTACGTAC', [feat('f', 2, 6)]);
  const steps = [d0];
  const h = oplog.createHistory(d0, null, 300, clock);
  let cur = d0;
  for (const [pos, text] of [[3, 'TT'], [0, 'G'], [8, 'CCC']]) { cur = edit.insert(cur, pos, text); steps.push(cur); h.commit(cur, null, null, 'ins ' + text); }
  h.dropCache();
  for (let i = steps.length - 1; i > 0; i--) assert.deepStrictEqual(h.undo().doc, steps[i - 1]);
  h.dropCache();
  for (let i = 1; i < steps.length; i++) assert.deepStrictEqual(h.redo().doc, steps[i]);
  h.dropCache();
  assert.deepStrictEqual(h.goto(1).doc, steps[1]);
  assert.deepStrictEqual(h.goto(3).doc, steps[3]);
  assert.deepStrictEqual(h.goto(0).doc, steps[0]);
  assert.deepStrictEqual(h.verify(), []);
});

test('R-3 undoing back to a document that was saved gives the very same object, so the tab is not left marked as changed', () => {
  const d0 = make('ACGT', []);
  const h = edit.createHistory(d0, null);
  h.commit(edit.insert(d0, 4, 'A'), null, null, 'x');
  assert.strictEqual(h.undo().doc, d0);
});

test('R-4 the log folds into the same state the history shows (replay is the reference)', () => {
  const d0 = make('ACGTACGTACGT', [feat('f', 0, 4), feat('g', 6, 10)]);
  const h = oplog.createHistory(d0, null, 300, clock);
  let cur = d0;
  cur = edit.remove(cur, 2, 7); h.commit(cur, null, null, 'a');
  cur = edit.insert(cur, 1, 'TTTT'); h.commit(cur, null, null, 'b');
  h.undo(); h.undo(); h.redo();
  cur = edit.insert(h.current().doc, 0, 'C'); h.commit(cur, null, null, 'c');
  h.undo(); h.goto(0); h.goto(2);
  const r = oplog.replay(d0, h.events());
  assert.strictEqual(r.at, h.list().findIndex(x => x.current));
  assert.deepStrictEqual(r.doc, h.current().doc);
  assert.deepStrictEqual(r.line.map(o => o.label), ['a', 'c']);
});

test('R-5 a new edit after an undo drops the redo line but the dropped record stays in the log', () => {
  const d0 = make('ACGT', []);
  const h = oplog.createHistory(d0, null, 300, clock);
  const d1 = edit.insert(d0, 4, 'A'); h.commit(d1, null, null, 'one');
  const d2 = edit.insert(d1, 5, 'C'); h.commit(d2, null, null, 'two');
  h.undo();
  h.commit(edit.insert(d1, 0, 'G'), null, null, 'three');
  assert.strictEqual(h.canRedo(), false);
  assert.deepStrictEqual(h.list().map(x => x.label), ['Opened', 'one', 'three']);
  const written = h.events().filter(e => e.t === 'op').map(e => e.op.label);
  assert.deepStrictEqual(written, ['one', 'two', 'three'], 'the undone record is still in the log');
});

test('R-6 the oldest steps are folded into the starting point past the limit, and their names are kept', () => {
  let d = { seq: 'A', features: [], molecule: 'DNA' };
  const h = oplog.createHistory(d, null, 5, clock);
  const docs = [d];
  for (let i = 0; i < 9; i++) { d = Object.assign({}, d, { seq: d.seq + 'C' }); docs.push(d); h.commit(d, null, null, 'step ' + i); }
  assert.strictEqual(h.list().length, 5);
  assert.deepStrictEqual(h.archive().map(x => x.label), ['step 0', 'step 1', 'step 2', 'step 3']);
  assert.strictEqual(h.list()[0].label, 'step 4');
  h.dropCache();
  assert.deepStrictEqual(h.goto(0).doc, docs[5]);
  for (let i = 0; i < 4; i++) h.undo();
  assert.strictEqual(h.canUndo(), false);
  assert.deepStrictEqual(h.verify(), []);
});

test('R-7 the log is plain data: it can be written out, read back and replayed', () => {
  const d0 = make('ACGTACGT', [feat('f', 1, 3)]);
  const h = oplog.createHistory(d0, null, 300, clock);
  h.commit(edit.insert(d0, 2, 'TTT'), { from: 5, to: 5 }, { from: 2, to: 2 }, 'typed');
  h.commit(Object.assign({}, h.current().doc, { circular: true }), null, null, 'Made circular');
  const text = JSON.stringify(h.events());
  const back = oplog.replay(d0, JSON.parse(text));
  assert.deepStrictEqual(back.doc, h.current().doc);
  assert.deepStrictEqual(back.line.map(o => o.kind), ['sequence', 'topology']);
});

test('R-8 a record is never changed after it is written: what the log hands out is a copy', () => {
  const d0 = make('ACGTACGT', [feat('f', 1, 3)]);
  const h = oplog.createHistory(d0, null, 300, clock);
  h.commit(edit.insert(d0, 2, 'TTT'), null, null, 'typed');
  const before = JSON.stringify(h.events());
  h.events()[0].op.label = 'tampered';
  h.ops()[0].patch.seq.ins = 'GGG';
  assert.strictEqual(JSON.stringify(h.events()), before);
  h.dropCache(); h.undo(); h.dropCache();
  h.redo();
  assert.strictEqual(h.current().doc.seq, 'ACTTTGTACGT');
});

test('R-9 random edit, undo, redo and jump sequences always agree with a replay of the log', () => {
  for (let seed = 1; seed <= 40; seed++) {
    const r = rng(seed);
    const d0 = make('ACGTTGCAACGTACGTTAGC', [feat('f', 2, 9), feat('g', 10, 18)], { circular: r() < 0.5 });
    const h = oplog.createHistory(d0, null, 12, clock);
    let cur = d0;
    for (let k = 0; k < 40; k++) {
      const x = r();
      if (x < 0.5) {
        const n = cur.seq.length, p = Math.floor(r() * (n + 1));
        cur = r() < 0.6 ? edit.insert(cur, p, 'ACGT'.repeat(1 + Math.floor(r() * 3))) : (n > 8 ? edit.remove(cur, Math.min(p, n - 3), Math.min(n, Math.min(p, n - 3) + 1 + Math.floor(r() * 3))) : cur);
        h.commit(cur, null, null, 'e' + k);
      } else if (x < 0.7) { const s = h.undo(); if (s) cur = s.doc; }
      else if (x < 0.85) { const s = h.redo(); if (s) cur = s.doc; }
      else { const s = h.goto(Math.floor(r() * h.list().length)); if (s) cur = s.doc; }
      if (r() < 0.2) h.dropCache();
      assert.deepStrictEqual(h.current().doc, cur);
    }
    assert.deepStrictEqual(h.verify(), [], 'seed ' + seed);
    const rep = oplog.replay(d0, h.events());
    assert.deepStrictEqual(rep.doc, h.current().doc, 'seed ' + seed);
  }
});

test('R-10 the history list keeps its shape: one row per state, the current one marked, lengths and annotation counts', () => {
  const d0 = make('ACGTACGT', [feat('f', 1, 3)]);
  const h = edit.createHistory(d0, null);
  const d1 = edit.remove(d0, 0, 4);
  h.commit(d1, null, null, 'Deleted 4 bp');
  const rows = h.list();
  assert.deepStrictEqual(rows.map(r => [r.index, r.label, r.current, r.length, r.features]), [[0, 'Opened', false, 8, 1], [1, 'Deleted 4 bp', true, 4, 0]]);
});
