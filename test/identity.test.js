// Spec 01 step 7: moves and renames followed by identifier, copies of a file with the same identifier, and what a Save writes.
const test = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const crypto = require('node:crypto');
const F = require('../app/js/core/formats.js');
const I = require('../app/js/store/identity.js');
const rootsLib = require('../electron/roots.js');
const folders = require('../electron/folders.js');
const identityHost = require('../electron/identity-host.js');

const tmp = p => fs.mkdtempSync(path.join(os.tmpdir(), p));
const gb = (name, seq, id) => F.writeGenBank(F.makeDoc({ name, seq: seq || 'ACGTACGTAC', circular: false, meta: id ? { source: { qualifiers: { clonebio_id: [id] } } } : {} }));
const sleep = ms => new Promise(r => setTimeout(r, ms));
const waitUntil = async (fn, ms) => { for (let i = 0; i < (ms || 15000) / 20; i++) { if (fn()) return; await sleep(20); } if (!fn()) throw new Error('timed out'); };
const sha = p => crypto.createHash('sha256').update(fs.readFileSync(p)).digest('hex');
const A = '0192f4a8-3c1e-7a52-b8d4-5e0c1f2a9b73', B = '0192f4a9-1111-7a52-b8d4-5e0c1f2a9b74';

function setup(nRoots) {
  const base = tmp('cb-ident-'), data = path.join(base, 'data');
  fs.mkdirSync(data);
  let n = 0;
  const roots = rootsLib.create({ file: path.join(data, 'roots.json'), mintId: () => 'id' + (++n) }).load();
  const dirs = [], ids = [];
  for (let i = 0; i < (nRoots || 1); i++) { const d = path.join(base, 'lab' + i); fs.mkdirSync(d); dirs.push(d); ids.push(roots.addFolder(d).rootId); }
  const events = [];
  const svc = folders.create({ roots, userData: () => data, deviceId: () => 'abcd1234ffff', emit: (ch, p) => events.push([ch, p]), debounce: 40, maxWait: 300, saveEvery: 0, isNetwork: async () => false });
  return { base, data, roots, dirs, ids, svc, events, done: () => { svc.closeAll(); fs.rmSync(base, { recursive: true, force: true }); } };
}
const changes = ev => ev.filter(e => e[0] === 'folder:changed').map(e => e[1]);

test('which of several files with one identifier is the original: the anchor, then the one seen first, else nobody knows', () => {
  const R = I.resolveDuplicates;
  const a = { key: 'r:a.gb', ft: 0 }, b = { key: 'r:b.gb', ft: 5000 }, c = { key: 'r:c.gb', ft: 0 };
  assert.strictEqual(R([a], null).status, 'resolved');
  let r = R([a, b], null);
  assert.deepStrictEqual([r.status, r.original.key, r.copies.map(x => x.key)], ['resolved', 'r:a.gb', ['r:b.gb']], 'the one seen first');
  r = R([a, c], null);
  assert.deepStrictEqual([r.status, r.original], ['unresolved', null], 'two seen at the first look: nobody knows');
  r = R([a, b], { key: 'r:b.gb' });
  assert.strictEqual(r.original.key, 'r:b.gb', 'the anchor wins over the order');
  r = R([a, c], { key: 'r:gone.gb' });
  assert.strictEqual(r.status, 'unresolved', 'an anchor that points nowhere says nothing');
  r = R([{ key: 'x', ft: 100 }, { key: 'y', ft: 200 }, { key: 'z', ft: 200 }], null);
  assert.strictEqual(r.original.key, 'x');
});

test('a Save writes the identifier the sequence has; a new one for a file with none, an unreadable one, or a copy', () => {
  const mint = () => 'NEW', nowIso = '2026-11-12T00:00:00.000Z';
  assert.deepStrictEqual(I.planId({ current: { id: A }, mint, nowIso }), { id: A, parent: null, history: [], minted: false });
  assert.deepStrictEqual(I.planId({ current: { id: null }, remembered: B, mint, nowIso }).id, B, 'what the tab remembers survives an undo that took the metadata back');
  const none = I.planId({ current: { id: null, unreadable: false }, mint, nowIso });
  assert.deepStrictEqual([none.id, none.minted, none.history], ['NEW', true, []]);
  const bad = I.planId({ current: { id: null, unreadable: true }, mint, nowIso });
  assert.strictEqual(bad.history[0].label, 'Replaced an unreadable identifier');
  const copy = I.planId({ current: { id: A }, decision: 'new', name: 'pUC19.gb', mint, nowIso });
  assert.deepStrictEqual([copy.id, copy.parent, copy.history[0].label], ['NEW', A, 'Copied from pUC19.gb']);
});

test('only an unedited file of a format that carries identifiers is patched', () => {
  const P = I.planPatchOrFull, ok = { dirty: false, ownFile: true, carries: true, sameFormat: true, multiRecord: false };
  assert.strictEqual(P(ok), 'patch');
  for (const k of ['dirty', 'multiRecord']) assert.strictEqual(P(Object.assign({}, ok, { [k]: true })), 'full', k);
  for (const k of ['ownFile', 'carries', 'sameFormat']) assert.strictEqual(P(Object.assign({}, ok, { [k]: false })), 'full', k);
});

test('a file renamed in its folder is one rename by identifier and its bytes are untouched; the order of first sight is kept', async () => {
  const t = setup(1);
  try {
    fs.writeFileSync(path.join(t.dirs[0], 'a.gb'), gb('a', 'ACGTACGTAC', A));
    await t.svc.listDir(t.ids[0], '', null); await t.svc.indexReady(t.ids[0]);
    const before = sha(path.join(t.dirs[0], 'a.gb'));
    fs.renameSync(path.join(t.dirs[0], 'a.gb'), path.join(t.dirs[0], 'moved.gb'));
    await waitUntil(() => changes(t.events).some(c => c.renamed.length));
    const c = changes(t.events).find(x => x.renamed.length);
    assert.deepStrictEqual(c.renamed, [{ from: 'a.gb', to: 'moved.gb' }]);
    assert.strictEqual(sha(path.join(t.dirs[0], 'moved.gb')), before);
    assert.strictEqual(t.svc.entriesWithId(A)[0].ft, 0, 'still the first one the folder saw');
  } finally { t.done(); }
});

test('a file with no identifier is followed by its fingerprint, and two identical ones are not guessed at', async () => {
  const t = setup(1);
  try {
    fs.writeFileSync(path.join(t.dirs[0], 'plain.gb'), gb('plain', 'ACGTTTGACA'));
    fs.writeFileSync(path.join(t.dirs[0], 'twin1.gb'), gb('twin', 'GGGGCCCCAA')); fs.writeFileSync(path.join(t.dirs[0], 'twin2.gb'), gb('twin', 'GGGGCCCCAA'));
    await t.svc.listDir(t.ids[0], '', null); await t.svc.indexReady(t.ids[0]);
    fs.renameSync(path.join(t.dirs[0], 'plain.gb'), path.join(t.dirs[0], 'plain-renamed.gb'));
    await waitUntil(() => changes(t.events).some(c => c.renamed.length));
    assert.deepStrictEqual(changes(t.events).find(x => x.renamed.length).renamed, [{ from: 'plain.gb', to: 'plain-renamed.gb' }]);
    t.events.length = 0;
    fs.renameSync(path.join(t.dirs[0], 'twin1.gb'), path.join(t.dirs[0], 'twin1-new.gb')); fs.renameSync(path.join(t.dirs[0], 'twin2.gb'), path.join(t.dirs[0], 'twin2-new.gb'));
    await waitUntil(() => changes(t.events).some(c => c.removed.length && c.added.length));
    const c = changes(t.events).find(x => x.removed.length && x.added.length);
    assert.deepStrictEqual(c.renamed, [], 'identical copies are removed plus added');
    assert.deepStrictEqual([c.removed.map(x => x.rel).sort(), c.added.map(x => x.rel).sort()], [['twin1.gb', 'twin2.gb'], ['twin1-new.gb', 'twin2-new.gb']]);
  } finally { t.done(); }
});

test('a file moved from one folder to another folder of the bench is followed across the two', async () => {
  const t = setup(2);
  try {
    fs.writeFileSync(path.join(t.dirs[0], 'seq.gb'), gb('seq', 'ACGTACGTAC', A));
    fs.writeFileSync(path.join(t.dirs[0], 'plain.gb'), gb('plain', 'TTTTGGGGAC'));
    for (const id of t.ids) { await t.svc.listDir(id, '', null); await t.svc.indexReady(id); }
    fs.renameSync(path.join(t.dirs[0], 'seq.gb'), path.join(t.dirs[1], 'seq.gb'));
    fs.renameSync(path.join(t.dirs[0], 'plain.gb'), path.join(t.dirs[1], 'plain-here.gb'));
    await waitUntil(() => changes(t.events).filter(c => c.renamed.length).flatMap(c => c.renamed).length >= 2, 8000);
    const moves = changes(t.events).filter(c => c.renamed.length).flatMap(c => c.renamed.map(r => Object.assign({ rootId: c.rootId }, r)));
    assert.ok(moves.some(m => m.rootId === t.ids[1] && m.fromRootId === t.ids[0] && m.from === 'seq.gb' && m.to === 'seq.gb'), 'by identifier');
    assert.ok(moves.some(m => m.rootId === t.ids[1] && m.fromRootId === t.ids[0] && m.from === 'plain.gb' && m.to === 'plain-here.gb'), 'by fingerprint');
    assert.strictEqual(t.svc.entriesWithId(A).length, 1);
  } finally { t.done(); }
});

test('copies of a file with the same identifier are marked, never modified, and resolved by what was seen first', async () => {
  const t = setup(1);
  try {
    fs.writeFileSync(path.join(t.dirs[0], 'orig.gb'), gb('orig', 'ACGTACGTAC', A));
    await t.svc.listDir(t.ids[0], '', null); await t.svc.indexReady(t.ids[0]);
    assert.deepStrictEqual(t.svc.duplicates(t.ids[0]), []);
    const before = sha(path.join(t.dirs[0], 'orig.gb'));
    fs.copyFileSync(path.join(t.dirs[0], 'orig.gb'), path.join(t.dirs[0], 'orig copy.gb'));
    await waitUntil(() => changes(t.events).some(c => c.dups && c.dups.length));
    assert.deepStrictEqual(changes(t.events).find(c => c.dups.length).dups.sort(), ['orig copy.gb', 'orig.gb']);
    assert.strictEqual(sha(path.join(t.dirs[0], 'orig.gb')), before, 'neither file was touched');
    assert.strictEqual(sha(path.join(t.dirs[0], 'orig copy.gb')), before);
    const d = await t.svc.details(t.ids[0], ['orig copy.gb']);
    assert.strictEqual(d[0].dup, true);
    assert.deepStrictEqual(fs.readdirSync(t.dirs[0]).sort(), ['orig copy.gb', 'orig.gb'], 'no file was added, removed or renamed');
    const asked = [];
    const host = identityHost.create({ folders: t.svc, ask: async (m, dt, buttons) => { asked.push([m, buttons]); return 1; } });
    // saving the original: no question; saving the copy: it is a copy, and says so before it is given an identifier of its own
    assert.strictEqual((await host.check({ path: path.join(t.dirs[0], 'orig.gb'), id: A })).decision, 'keep');
    assert.strictEqual(asked.length, 0);
    const r = await host.check({ path: path.join(t.dirs[0], 'orig copy.gb'), id: A });
    assert.deepStrictEqual([r.decision, asked.length], ['new', 1]);
    assert.match(asked[0][0], /same identifier as "orig\.gb"/);
    assert.deepStrictEqual(asked[0][1], ['Cancel', 'Save with a new identifier']);
    const c = await identityHost.create({ folders: t.svc, ask: async () => 0 }).check({ path: path.join(t.dirs[0], 'orig copy.gb'), id: A });
    assert.strictEqual(c.decision, 'cancel');
  } finally { t.done(); }
});

test('two copies seen at the first look are unresolved: the person is asked which is the original, and either answer changes no file', async () => {
  const t = setup(1);
  try {
    fs.writeFileSync(path.join(t.dirs[0], 'one.gb'), gb('one', 'ACGTACGTAC', A));
    fs.writeFileSync(path.join(t.dirs[0], 'two.gb'), gb('two', 'ACGTACGTAC', A));
    await t.svc.listDir(t.ids[0], '', null); await t.svc.indexReady(t.ids[0]);
    const h1 = sha(path.join(t.dirs[0], 'one.gb')), h2 = sha(path.join(t.dirs[0], 'two.gb'));
    const answers = [];
    const host = ans => identityHost.create({ folders: t.svc, ask: async (m, d, b) => { answers.push(b); return ans; } });
    assert.strictEqual((await host(1).check({ path: path.join(t.dirs[0], 'one.gb'), id: A })).decision, 'keep', 'this one is the original');
    assert.strictEqual((await host(2).check({ path: path.join(t.dirs[0], 'one.gb'), id: A })).decision, 'new', 'this one is a copy');
    assert.strictEqual((await host(0).check({ path: path.join(t.dirs[0], 'one.gb'), id: A })).decision, 'cancel');
    assert.deepStrictEqual(answers[0], ['Cancel', 'This one is the original', 'This one is a copy']);
    assert.deepStrictEqual([sha(path.join(t.dirs[0], 'one.gb')), sha(path.join(t.dirs[0], 'two.gb'))], [h1, h2]);
  } finally { t.done(); }
});

test('an attached note makes the anchor the tie-break; a sequence is found again by its identifier, then by its path', async () => {
  const t = setup(2);
  try {
    fs.writeFileSync(path.join(t.dirs[0], 'one.gb'), gb('one', 'ACGTACGTAC', A));
    fs.writeFileSync(path.join(t.dirs[1], 'two.gb'), gb('two', 'ACGTACGTAC', A));
    fs.writeFileSync(path.join(t.dirs[1], 'solo.gb'), gb('solo', 'TTTTAAAACC', B));
    for (const id of t.ids) { await t.svc.listDir(id, '', null); await t.svc.indexReady(id); }
    const host = identityHost.create({ folders: t.svc, ask: async () => { throw new Error('should not ask'); }, anchorOf: id => (id === A ? { rootId: t.ids[1], rel: 'two.gb' } : null) });
    assert.strictEqual((await host.check({ path: path.join(t.dirs[1], 'two.gb'), id: A })).decision, 'keep', 'the anchor says two.gb is the original');
    // a moved file: the old path does not exist, the identifier leads to the new place
    fs.renameSync(path.join(t.dirs[1], 'solo.gb'), path.join(t.dirs[0], 'solo-moved.gb'));
    await waitUntil(() => changes(t.events).some(c => c.renamed.length));
    const gone = path.join(t.dirs[1], 'solo.gb');
    let m = await t.svc.resolveId({ seqId: B, path: gone });
    assert.deepStrictEqual([m && path.basename(m.path), m && m.via], ['solo-moved.gb', 'id']);
    m = await t.svc.resolveId({ seqId: 'ffffffff-ffff-7fff-bfff-ffffffffffff', path: path.join(t.dirs[0], 'one.gb') });
    assert.strictEqual(m.via, 'path');
    assert.strictEqual(await t.svc.resolveId({ seqId: 'ffffffff-ffff-7fff-bfff-ffffffffffff', path: path.join(t.dirs[0], 'nothing.gb') }), null);
  } finally { t.done(); }
});

test('opening a folder, listing it and reading every header changes no file and creates no folder', async () => {
  const t = setup(1);
  try {
    fs.mkdirSync(path.join(t.dirs[0], 'sub'));
    fs.writeFileSync(path.join(t.dirs[0], 'a.gb'), gb('a', 'ACGTACGTAC', A));
    fs.writeFileSync(path.join(t.dirs[0], 'sub', 'b.gb'), gb('b', 'ACGTACGTAC'));
    const tree = () => fs.readdirSync(t.dirs[0], { recursive: true }).sort().map(n => n + ':' + (fs.statSync(path.join(t.dirs[0], n)).isFile() ? sha(path.join(t.dirs[0], n)) : 'dir')).join('|');
    const before = tree();
    await t.svc.listDir(t.ids[0], '', null); await t.svc.details(t.ids[0], ['a.gb', 'sub/b.gb']); await t.svc.indexReady(t.ids[0]); t.svc.flush();
    t.svc.duplicates(t.ids[0]); t.svc.entriesWithId(A);
    assert.strictEqual(tree(), before);
    assert.ok(!fs.existsSync(path.join(t.dirs[0], '.clonebio')));
  } finally { t.done(); }
});
