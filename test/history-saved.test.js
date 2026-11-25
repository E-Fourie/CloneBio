// The operation log saved beside the file (Wave 1 spec 01 section 8, "saving the operation log to disk"): additive, one record per sequence,
// never a change to the person's own files.
const test = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const crypto = require('node:crypto');
const SC = require('../app/js/store/sidecar.js');
const oplog = require('../app/js/core/oplog.js');
const edit = require('../app/js/core/edit.js');
const F = require('../app/js/core/formats.js');
const rootsLib = require('../electron/roots.js');
const sidecarHost = require('../electron/sidecar-host.js');

const ID = '0192f4a8-3c1e-7a52-b8d4-5e0c1f2a9b73';
const SEQ = 'ATGCGTACGTTAGCCGATCGATTACGGATCCGATTACAGGCTTAAGCTAGC';
const sha = b => crypto.createHash('sha256').update(b).digest('hex');
const make = () => F.makeDoc({ name: 't', seq: SEQ, circular: false, features: [] });

function fixture() {
  const base = fs.mkdtempSync(path.join(os.tmpdir(), 'cb-hist-')), data = path.join(base, 'data'), root = path.join(base, 'lab');
  fs.mkdirSync(data); fs.mkdirSync(root);
  let n = 0, t = 1_700_000_000_000;
  const mintId = () => { n++; return '0192f4a8-' + String(1000 + n).padStart(4, '0') + '-7a52-b8d4-5e0c1f2a9b' + String(n).padStart(2, '0'); };
  const roots = rootsLib.create({ file: path.join(data, 'roots.json'), mintId: () => 'id' + (++n) }).load();
  roots.addFolder(root);
  const host = sidecarHost.create({ roots, now: () => (t += 1000), mintId, platform: 'darwin', onRecords: () => {} });
  return { base, root, host, done: () => { host.unwatchAll(); fs.rmSync(base, { recursive: true, force: true }); } };
}
// a session: three edits, one undone
function session() {
  const d0 = make();
  const h = edit.createHistory(d0, null);
  let d = d0;
  d = edit.insert(d, 10, 'GGG'); h.commit(d, null, null, 'Insert GGG');
  d = edit.remove(d, 0, 4); h.commit(d, null, null, 'Delete 4');
  d = Object.assign({}, d, { name: 'renamed' }); h.commit(d, null, null, 'Rename');
  h.undo();
  return { d0, h, current: h.current().doc };
}

test('a saved history comes back as the same steps, in the same position, and Redo still works', () => {
  const s = session();
  const snap = JSON.parse(JSON.stringify(s.h.snapshot()));
  assert.deepStrictEqual(snap.ops.map(o => o.label), ['Insert GGG', 'Delete 4', 'Rename']);
  assert.strictEqual(snap.at, 2);
  const back = oplog.restore(s.current, snap, null, 300, () => 1);
  assert.deepStrictEqual(back.list().map(r => [r.label, r.current]), [['Opened', false], ['Insert GGG', false], ['Delete 4', true], ['Rename', false]]);
  assert.deepStrictEqual(back.verify(), []);
  assert.ok(oplog.deepEqual(back.list()[0] && back.current().doc, s.current));
  back.undo(); back.undo();
  assert.strictEqual(back.current().doc.seq, SEQ, 'two undos reach the sequence as first opened');
  back.redo(); back.redo(); back.redo();
  assert.strictEqual(back.current().doc.name, 'renamed');
});

test('a history that does not fit the file is refused, not loaded onto something else', () => {
  const s = session();
  const snap = JSON.parse(JSON.stringify(s.h.snapshot()));
  assert.throws(() => oplog.restore(Object.assign({}, s.current, { seq: 'A'.repeat(s.current.seq.length) }), snap), /does not fit/);
  assert.throws(() => oplog.restore(s.current, { ops: snap.ops, at: 9 }), /not a saved history/);
  assert.throws(() => oplog.restore(s.current, { ops: 'x', at: 0 }), /not a saved history/);
  const h = edit.createHistory(make(), null);
  h.commit(edit.insert(make(), 1, 'A'), null, null, 'x');
  assert.throws(() => h.load(snap.ops, 0), /before the first edit/);
});

test('the record is made only on request, is replaced (not piled up) when saved again, and never touches the sequence file', () => {
  const fx = fixture();
  try {
    const file = path.join(fx.root, 'a.gb');
    const bytes = F.writeGenBank(make());
    fs.writeFileSync(file, bytes);
    const before = sha(fs.readFileSync(file));
    assert.ok(!fs.existsSync(path.join(fx.root, '.clonebio')), 'nothing exists before a request');
    const loc = fx.host.locate(file);
    fx.host.ensure(loc);
    const s = session();
    const snap = s.h.snapshot();
    const rec = fx.host.saveHistory(loc.dir, { id: ID }, { ops: snap.ops, at: snap.at, seqSha256: sha(s.current.seq) });
    assert.strictEqual(rec.kind, 'history');
    assert.deepStrictEqual(SC.validate(rec), []);
    assert.strictEqual(fs.readdirSync(path.join(loc.dir, 'records', 'history')).length, 1);
    // saving again after one more step replaces the steps in the same record
    const again = fx.host.saveHistory(loc.dir, { id: ID }, { ops: snap.ops.slice(0, 2), at: 1 });
    assert.strictEqual(again.id, rec.id);
    assert.strictEqual(again.created, rec.created);
    assert.notStrictEqual(again.modified, rec.modified);
    assert.strictEqual(fs.readdirSync(path.join(loc.dir, 'records', 'history')).length, 1);
    const got = fx.host.loadHistory(loc.dir, { id: ID });
    assert.strictEqual(got.ops.length, 2);
    assert.strictEqual(got.at, 1);
    assert.strictEqual(fx.host.loadHistory(loc.dir, { id: '0192f4a8-9999-7a52-b8d4-5e0c1f2a9b99' }), null, 'another sequence has none');
    // the user's own file is byte for byte as it was, and the folder holds only the sidecar
    assert.strictEqual(sha(fs.readFileSync(file)), before);
    assert.deepStrictEqual(fs.readdirSync(fx.root).sort(), ['.clonebio', 'a.gb']);
    // the saved steps read back and restore onto the right document
    const atOne = oplog.applyPatch(make(), snap.ops[0].patch);
    const restored = oplog.restore(atOne, { ops: got.ops, at: got.at });
    assert.strictEqual(restored.canRedo(), true);
    // it is listed with the owner's items but is not a note: the report counts it
    const rep = fx.host.report(loc, () => true);
    assert.ok(rep.lines.some(l => /1 saved history/.test(l)), rep.lines.join('|'));
    assert.deepStrictEqual(rep.problems, []);
    assert.strictEqual(rep.counts.history, 1);
  } finally { fx.done(); }
});

test('nothing to keep, too many steps and hostile records are refused', () => {
  const fx = fixture();
  try {
    const file = path.join(fx.root, 'a.gb'); fs.writeFileSync(file, 'x');
    const loc = fx.host.locate(file); fx.host.ensure(loc);
    assert.throws(() => fx.host.saveHistory(loc.dir, { id: ID }, { ops: [], at: 0 }), /no steps/);
    const s = session(), good = s.h.snapshot();
    const mk = ops => SC.newHistory({ id: ID, owner: { id: ID }, ops, at: 0, created: '2026-11-10T09:31:12.404Z' });
    assert.deepStrictEqual(SC.validate(mk(good.ops)), []);
    assert.ok(SC.validate(mk([{ id: 1, label: 'x', kind: 'o', at: 1, patch: { seq: null, set: { seq: [1, 2] } } }])).length, 'a step may not name seq under set');
    assert.ok(SC.validate(mk([{ id: 1, label: 'x', kind: 'o', at: 1, patch: { seq: { at: -1, del: '', ins: '' }, set: {} } }])).length);
    assert.ok(SC.validate(mk([{ id: 1, label: 'x', kind: 'o', at: 1, patch: { seq: null, set: { 'a b': [1, 2] } } }])).length);
    assert.ok(SC.validate(Object.assign(mk(good.ops), { at: 99 })).length);
    assert.ok(SC.validate(Object.assign(mk(good.ops), { seqSha256: 'zz' })).length);
    assert.ok(SC.validate(mk(new Array(SC.LIMITS.historyOps + 1).fill(good.ops[0]))).length);
    assert.throws(() => fx.host.saveHistory(loc.dir, { id: ID }, { ops: new Array(SC.LIMITS.historyOps + 1).fill(good.ops[0]), at: 0 }), /more than/);
  } finally { fx.done(); }
});

test('steps saved before a Save came back after it: the header facts the Save added (identifier, date) do not stop them loading', () => {
  const d0 = F.parse('steps.gb', new TextEncoder().encode(F.writeGenBank(F.makeDoc({ name: 'steps', seq: 'ACGTACGTACGTACGTACGT' })))).docs[0];
  const h = edit.createHistory(d0, null);
  const d1 = edit.insert(d0, 10, 'TTTT'); h.commit(d1, null, null, 'Insert TTTT');
  const snap = JSON.parse(JSON.stringify(h.snapshot()));
  const stamped = require('../app/js/core/docid.js').stamp(d1, { id: ID });
  const fromDisk = F.parse('steps.gb', new TextEncoder().encode(F.writeGenBank(stamped))).docs[0];
  assert.notDeepStrictEqual(fromDisk.meta, d1.meta, 'the file read back has a header the edited copy never had');
  const back = oplog.restore(fromDisk, snap, null, 300, () => 1);
  assert.deepStrictEqual(back.list().map(r => [r.label, r.length]), [['Opened', 20], ['Insert TTTT', 24]]);
  assert.deepStrictEqual(back.verify(), []);
  back.undo();
  assert.strictEqual(back.current().doc.seq.length, 20);
  assert.ok(JSON.stringify(back.current().doc.meta).includes(ID), 'the identifier stays through Undo');
  back.redo();
  assert.strictEqual(back.current().doc.seq, d1.seq);
  // a different sequence is still refused
  assert.throws(() => oplog.restore(Object.assign({}, fromDisk, { seq: fromDisk.seq.slice(0, 11) + 'G' + fromDisk.seq.slice(12) }), snap, null, 300, () => 1), /does not fit/);
});
