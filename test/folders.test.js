const test = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const crypto = require('node:crypto');
const { EventEmitter } = require('node:events');
const F = require('../app/js/core/formats.js');
const rootsLib = require('../electron/roots.js');
const folders = require('../electron/folders.js');

const tmp = p => fs.mkdtempSync(path.join(os.tmpdir(), p));
const gb = (name, seq, id) => F.writeGenBank(F.makeDoc({ name, seq: seq || 'ACGTACGTAC', circular: false, meta: id ? { source: { qualifiers: { clonebio_id: [id] } } } : {} }));
const sleep = ms => new Promise(r => setTimeout(r, ms));
const waitUntil = async (fn, ms) => { for (let i = 0; i < (ms || 5000) / 20; i++) { if (fn()) return; await sleep(20); } if (!fn()) throw new Error('timed out'); };
// a hash of everything inside a folder (names, kinds and contents)
function treeHash(dir) {
  const h = crypto.createHash('sha256');
  const walk = d => { for (const n of fs.readdirSync(d).sort()) { const p = path.join(d, n), st = fs.lstatSync(p); h.update(path.relative(dir, p) + (st.isDirectory() ? '/' : ':' + fs.readFileSync(p).toString('base64'))); if (st.isDirectory()) walk(p); } };
  walk(dir); return h.digest('hex');
}
function setup(extra) {
  const base = tmp('cb-folders-'), data = path.join(base, 'data'), root = path.join(base, 'lab');
  fs.mkdirSync(data); fs.mkdirSync(root);
  let n = 0;
  const roots = rootsLib.create({ file: path.join(data, 'roots.json'), mintId: () => 'id' + (++n) }).load();
  const r = roots.addFolder(root);
  const events = [];
  const svc = folders.create(Object.assign({ roots, userData: () => data, deviceId: () => 'abcd1234ffff', emit: (ch, p) => events.push([ch, p]), debounce: 40, maxWait: 300, saveEvery: 0, isNetwork: async () => false }, extra || {}));
  return { base, data, root, roots, rootId: r.rootId, svc, events, done: () => { svc.closeAll(); fs.rmSync(base, { recursive: true, force: true }); } };
}
const changes = ev => ev.filter(e => e[0] === 'folder:changed').map(e => e[1]);
// listDir answers either { entries, next } or { error }. Reading .entries off an error gives "not iterable", which says
// nothing about what went wrong, so every call goes through here and a failure names the reason the service gave.
const listed = async (svc, rootId, dir, cursor) => {
  const r = await svc.listDir(rootId, dir, cursor);
  assert.ok(r && r.entries, 'listDir(' + JSON.stringify(dir) + ', ' + JSON.stringify(cursor) + ') gave no entries: ' + ((r && r.error) || JSON.stringify(r)));
  return r;
};

test('a folder lists in pages with no cap, folders first, names in natural order', async () => {
  const t = setup();
  try {
    for (let i = 1; i <= 2500; i++) fs.writeFileSync(path.join(t.root, 'seq' + i + '.gb'), gb('s' + i));
    fs.mkdirSync(path.join(t.root, 'sub')); fs.writeFileSync(path.join(t.root, 'sub', 'in.gb'), gb('in'));
    fs.writeFileSync(path.join(t.root, 'notes.txt'), 'x'); fs.writeFileSync(path.join(t.root, '.hidden.gb'), gb('h'));
    fs.mkdirSync(path.join(t.root, 'node_modules'));
    const all = []; let cursor = null, pages = 0;
    do { const r = await listed(t.svc, t.rootId, '', cursor); all.push(...r.entries); cursor = r.next; pages++; } while (cursor);
    assert.strictEqual(pages, 3);
    assert.strictEqual(all.length, 2501);
    assert.deepStrictEqual(all.slice(0, 3).map(e => e.name), ['sub', 'seq1.gb', 'seq2.gb']);
    assert.strictEqual(all[10].name, 'seq10.gb', 'numeric order, not seq10 before seq2');
    assert.ok(!all.some(e => /hidden|node_modules|notes/.test(e.name)));
    const sub = await t.svc.listDir(t.rootId, 'sub', null);
    assert.deepStrictEqual(sub.entries.map(e => e.rel), ['sub/in.gb']);
    assert.strictEqual((await t.svc.listDir(t.rootId, '../x', null)).error !== undefined, true);
  } finally { t.done(); }
});

test('looking at a folder changes nothing inside it and creates no hidden folder', async () => {
  const t = setup();
  try {
    fs.mkdirSync(path.join(t.root, 'a')); fs.writeFileSync(path.join(t.root, 'a', 'one.gb'), gb('one')); fs.writeFileSync(path.join(t.root, 'two.gb'), gb('two'));
    const before = treeHash(t.root), names = fs.readdirSync(t.root).sort();
    await t.svc.listDir(t.rootId, '', null); await t.svc.details(t.rootId, ['two.gb', 'a/one.gb']);
    await t.svc.indexReady(t.rootId);
    t.svc.flush();
    assert.strictEqual(treeHash(t.root), before);
    assert.deepStrictEqual(fs.readdirSync(t.root).sort(), names);
    assert.ok(fs.readdirSync(path.join(t.data, 'cache')).some(n => /^index-.*\.jsonl$/.test(n)), 'the index went to the app-data folder');
  } finally { t.done(); }
});

test('the index is used on the second run, rebuilt when deleted or corrupt, and ignored when made by another device', async () => {
  const t = setup();
  try {
    for (let i = 0; i < 40; i++) fs.writeFileSync(path.join(t.root, 'f' + i + '.gb'), gb('n' + i, 'ACGT'.repeat(i + 1)));
    await t.svc.listDir(t.rootId, '', null); await t.svc.indexReady(t.rootId); t.svc.flush();
    assert.strictEqual(t.svc.stats.scans, 40);
    t.svc.closeAll();
    const again = folders.create({ roots: t.roots, userData: () => t.data, deviceId: () => 'abcd1234ffff', emit() {}, saveEvery: 0, isNetwork: async () => false });
    await again.listDir(t.rootId, '', null); await again.indexReady(t.rootId);
    assert.strictEqual(again.stats.scans, 0, 'every file came from the cache');
    const det = await again.details(t.rootId, ['f3.gb']);
    assert.strictEqual(det[0].len, 16); assert.strictEqual(det[0].name, 'n3');
    again.closeAll();
    const cacheDir = path.join(t.data, 'cache'), file = path.join(cacheDir, fs.readdirSync(cacheDir)[0]);
    fs.writeFileSync(file, 'garbage');
    const rebuilt = folders.create({ roots: t.roots, userData: () => t.data, deviceId: () => 'abcd1234ffff', emit() {}, saveEvery: 0, isNetwork: async () => false });
    await rebuilt.listDir(t.rootId, '', null); await rebuilt.indexReady(t.rootId);
    assert.strictEqual(rebuilt.stats.scans, 40);
    rebuilt.closeAll();
    const other = folders.create({ roots: t.roots, userData: () => t.data, deviceId: () => '11112222aaaa', emit() {}, saveEvery: 0, isNetwork: async () => false });
    await other.listDir(t.rootId, '', null); await other.indexReady(t.rootId);
    assert.strictEqual(other.stats.scans, 40, 'a cache from another machine is not used');
    other.closeAll();
  } finally { t.done(); }
});

test('the index goes inside the folder only when the hidden folder is already there', async () => {
  const t = setup();
  try {
    fs.writeFileSync(path.join(t.root, 'a.gb'), gb('a'));
    fs.mkdirSync(path.join(t.root, '.clonebio'));
    await t.svc.listDir(t.rootId, '', null); await t.svc.indexReady(t.rootId); t.svc.flush();
    assert.ok(fs.existsSync(path.join(t.root, '.clonebio', 'cache', 'index-abcd1234.jsonl')));
    assert.ok(!fs.existsSync(path.join(t.data, 'cache')));
    assert.ok(!(await t.svc.listDir(t.rootId, '', null)).entries.some(e => e.name === '.clonebio'));
  } finally { t.done(); }
});

test('find searches the index by file name, sequence name and definition', async () => {
  const t = setup();
  try {
    fs.writeFileSync(path.join(t.root, 'x1.gb'), gb('GFP_cassette')); fs.writeFileSync(path.join(t.root, 'y2.gb'), gb('other'));
    await t.svc.listDir(t.rootId, '', null); await t.svc.indexReady(t.rootId);
    const r = t.svc.find(t.rootId, 'gfp');
    assert.deepStrictEqual(r.matches.map(m => m.rel), ['x1.gb']);
    assert.strictEqual(r.indexing, false);
    assert.deepStrictEqual(t.svc.find(t.rootId, 'Y2').matches.map(m => m.rel), ['y2.gb']);
  } finally { t.done(); }
});

test('a placeholder file (a size but no space on disk) is listed by name and never read', async () => {
  const t = setup();
  try {
    const f = path.join(t.root, 'cloud.gb');
    fs.writeFileSync(f, ''); fs.truncateSync(f, 200000);                    // sparse: the size is there, the blocks are not
    if (fs.statSync(f).blocks !== 0) return;                                // a file system that allocates anyway: the signal cannot be simulated here
    fs.writeFileSync(path.join(t.root, 'real.gb'), gb('real'));
    const r = await t.svc.listDir(t.rootId, '', null);
    assert.strictEqual(r.entries.find(e => e.name === 'cloud.gb').cloudOnly, true);
    assert.strictEqual(!!r.entries.find(e => e.name === 'real.gb').cloudOnly, false);
    await t.svc.indexReady(t.rootId);
    const d = (await t.svc.details(t.rootId, ['cloud.gb']))[0];
    assert.strictEqual(d.cloudOnly, true); assert.strictEqual(d.format, 'unknown');
    assert.strictEqual(t.svc.stats.scans, 2, 'the placeholder was recorded, not opened');
  } finally { t.done(); }
});

test('a burst of 500 new files is one report after the quiet time', async () => {
  const t = setup({ debounce: 200, maxWait: 2000 });
  try {
    await t.svc.listDir(t.rootId, '', null); await t.svc.indexReady(t.rootId);
    fs.mkdirSync(path.join(t.root, 'burst'));
    for (let i = 0; i < 500; i++) fs.writeFileSync(path.join(t.root, 'burst', 'n' + i + '.gb'), gb('n' + i));
    await waitUntil(() => changes(t.events).length > 0, 8000);
    await sleep(500);
    const c = changes(t.events);
    const total = c.reduce((n, x) => n + x.added.filter(a => a.kind === 'file').length, 0);
    assert.strictEqual(total, 500);
    assert.ok(c.length <= 2, 'reported in ' + c.length + ' messages');
  } finally { t.done(); }
});

test('files moved or renamed are reported as renames, by identifier then by fingerprint; copies are not guessed', async () => {
  const t = setup({ debounce: 200, maxWait: 2000 });
  try {
    fs.mkdirSync(path.join(t.root, 'a')); fs.mkdirSync(path.join(t.root, 'b'));
    fs.writeFileSync(path.join(t.root, 'a', 'withid.gb'), gb('withid', 'ACGTAC', '0192f4a8-3c1e-7a52-b8d4-5e0c1f2a9b73'));
    fs.writeFileSync(path.join(t.root, 'a', 'plain.gb'), gb('plain', 'GGGTTTAAA'));
    fs.writeFileSync(path.join(t.root, 'twin1.gb'), gb('twin', 'CCCCCC')); fs.writeFileSync(path.join(t.root, 'twin2.gb'), gb('twin', 'CCCCCC'));
    await t.svc.listDir(t.rootId, '', null); await t.svc.listDir(t.rootId, 'a', null); await t.svc.indexReady(t.rootId);
    fs.renameSync(path.join(t.root, 'a', 'withid.gb'), path.join(t.root, 'b', 'moved.gb'));
    fs.renameSync(path.join(t.root, 'a', 'plain.gb'), path.join(t.root, 'a', 'renamed.gb'));
    fs.renameSync(path.join(t.root, 'twin1.gb'), path.join(t.root, 'twin3.gb'));
    fs.copyFileSync(path.join(t.root, 'twin2.gb'), path.join(t.root, 'twin4.gb'));
    await waitUntil(() => changes(t.events).length > 0, 8000); await sleep(400);
    const all = changes(t.events), renamed = all.flatMap(c => c.renamed), added = all.flatMap(c => c.added.map(x => x.rel)), removed = all.flatMap(c => c.removed.map(x => x.rel));
    assert.ok(renamed.some(r => r.from === 'a/withid.gb' && r.to === 'b/moved.gb'), JSON.stringify(all));
    assert.ok(renamed.some(r => r.from === 'a/plain.gb' && r.to === 'a/renamed.gb'));
    assert.ok(!renamed.some(r => /twin/.test(r.from)), 'identical files are not paired');
    assert.ok(removed.includes('twin1.gb') && added.includes('twin3.gb') && added.includes('twin4.gb'));
  } finally { t.done(); }
});

test('the app\'s own writes are not echoed, but another program\'s change is, and the hidden folder is ignored', async () => {
  const t = setup();
  try {
    const f = path.join(t.root, 'mine.gb');
    fs.writeFileSync(f, gb('mine')); fs.writeFileSync(path.join(t.root, 'theirs.gb'), gb('theirs'));
    await t.svc.listDir(t.rootId, '', null); await t.svc.indexReady(t.rootId);
    const text = gb('mine', 'ACGTACGTACGTACGT');
    t.svc.noteOwnWrite(f, crypto.createHash('sha256').update(text).digest('hex'));
    fs.writeFileSync(f, text);
    await sleep(500);
    assert.strictEqual(changes(t.events).flatMap(c => c.changed).length, 0, 'our own save is not reported');
    fs.mkdirSync(path.join(t.root, '.clonebio', 'records'), { recursive: true });
    fs.writeFileSync(path.join(t.root, '.clonebio', 'records', 'x.json'), '{}');
    fs.writeFileSync(path.join(t.root, '.~clonebio-ab12.tmp'), 'x');
    await sleep(400);
    assert.strictEqual(changes(t.events).length, 0, 'the hidden folder and temporary files do not reach the list');
    fs.writeFileSync(path.join(t.root, 'theirs.gb'), gb('theirs', 'TTTTTTTTTTTT'));
    await waitUntil(() => changes(t.events).flatMap(c => c.changed).some(c => c.rel === 'theirs.gb'), 5000);
  } finally { t.done(); }
});

test('too many events at once, a dropped event, or a watcher that fails each lead to a full rescan; polling finds changes where watching is not possible', async () => {
  // a watcher that the test drives by hand
  const fake = new EventEmitter(); let cb = null; fake.close = () => {};
  const t = setup({ watch: (_p, _o, fn) => { cb = fn; return fake; }, overflow: 50 });
  try {
    fs.writeFileSync(path.join(t.root, 'a.gb'), gb('a'));
    await t.svc.listDir(t.rootId, '', null); await t.svc.indexReady(t.rootId);
    const base = t.svc.stats.fullRescans;
    fs.writeFileSync(path.join(t.root, 'b.gb'), gb('b'));
    for (let i = 0; i < 300; i++) cb('rename', 'x' + i + '.gb');           // far more events than the limit
    await waitUntil(() => changes(t.events).length > 0, 5000);
    assert.ok(t.svc.stats.fullRescans > base, 'a full rescan ran');
    assert.ok(changes(t.events)[0].added.some(a => a.rel === 'b.gb'));
    // an error from the watcher
    const n = t.svc.stats.fullRescans;
    fs.writeFileSync(path.join(t.root, 'c.gb'), gb('c'));
    fake.emit('error', new Error('overflow'));
    await waitUntil(() => t.svc.stats.fullRescans > n, 5000);
    await waitUntil(() => changes(t.events).flatMap(c => c.added).some(a => a.rel === 'c.gb'), 5000);
  } finally { t.done(); }
  // watching impossible: polling on a timer
  let tick = null;
  const p = setup({ watch: () => { throw new Error('no recursive watching'); }, timers: { setInterval: fn => { tick = fn; return 1; }, clearInterval() {} } });
  try {
    fs.writeFileSync(path.join(p.root, 'a.gb'), gb('a'));
    await p.svc.listDir(p.rootId, '', null); await p.svc.indexReady(p.rootId);
    await waitUntil(() => tick, 3000);
    fs.writeFileSync(path.join(p.root, 'late.gb'), gb('late'));
    tick();
    await waitUntil(() => changes(p.events).flatMap(c => c.added).some(a => a.rel === 'late.gb'), 5000);
  } finally { p.done(); }
  // a network folder is polled, not watched
  let watched = false, polled = false;
  const q = setup({ isNetwork: async () => true, watch: () => { watched = true; return fake; }, timers: { setInterval: () => { polled = true; return 1; }, clearInterval() {} } });
  try { await q.svc.listDir(q.rootId, '', null); await q.svc.indexReady(q.rootId); await sleep(50); assert.ok(polled && !watched); } finally { q.done(); }
});

test('only files inside the folder can be resolved; a link that leaves it cannot', async () => {
  const t = setup();
  try {
    const outside = path.join(t.base, 'secret.gb'); fs.writeFileSync(outside, gb('s'));
    fs.symlinkSync(outside, path.join(t.root, 'link.gb'));
    fs.writeFileSync(path.join(t.root, 'ok.gb'), gb('ok'));
    fs.symlinkSync(path.join(t.root, 'ok.gb'), path.join(t.root, 'inlink.gb'));
    fs.symlinkSync(t.base, path.join(t.root, 'dirlink'));
    await t.svc.listDir(t.rootId, '', null);
    assert.strictEqual(t.svc.resolve(t.rootId, 'ok.gb'), path.join(t.root, 'ok.gb'));
    assert.strictEqual(t.svc.resolve(t.rootId, 'link.gb'), null);
    assert.ok(t.svc.resolve(t.rootId, 'inlink.gb'));
    assert.strictEqual(t.svc.resolve(t.rootId, '../secret.gb'), null);
    assert.strictEqual(t.svc.resolve(t.rootId, 'dirlink/secret.gb'), null);
    const r = await t.svc.listDir(t.rootId, '', null);
    assert.ok(!r.entries.some(e => e.name === 'dirlink'), 'a linked folder is not followed');
    assert.strictEqual(r.entries.find(e => e.name === 'link.gb').linkOutside, true);
    assert.ok((await t.svc.listDir(t.rootId, 'dirlink', null)).error);
  } finally { t.done(); }
});

test('a large folder lists in pages without a cap and without long pauses', async () => {
  const count = process.env.CLONEBIO_HUGE ? 100000 : 10000, dirs = process.env.CLONEBIO_HUGE ? 1000 : 50;
  const t = setup();
  let spinning = true;
  try {
    const body = gb('x');
    for (let d = 0; d < dirs; d++) fs.mkdirSync(path.join(t.root, 'd' + d));
    for (let i = 0; i < count; i++) fs.writeFileSync(path.join(t.root, 'd' + (i % dirs), 'f' + i + '.gb'), body);
    fs.writeFileSync(path.join(t.root, 'flat0.gb'), body);
    // the event loop keeps turning while the listing and the background index work: count the turns it gets (no clock is read).
    // The loop is stopped in the finally below: if an assertion between here and there fails, an unstopped setImmediate chain
    // keeps the process alive and the whole run hangs with nothing printed, instead of failing.
    let turns = 0; (function spin() { if (spinning) setImmediate(() => { turns++; spin(); }); })();
    const top = await t.svc.listDir(t.rootId, '', null);
    assert.strictEqual(top.entries.length, Math.min(1000, dirs + 1), 'one page');
    let seen = 0;
    for (let d = 0; d < Math.min(dirs, 5); d++) { let cursor = null; do { const r = await listed(t.svc, t.rootId, 'd' + d, cursor); seen += r.entries.length; cursor = r.next; } while (cursor); }
    assert.strictEqual(seen, 5 * (count / dirs));
    await t.svc.indexReady(t.rootId);
    spinning = false;
    assert.strictEqual(t.svc.find(t.rootId, 'f1').matches.length > 0, true);
    assert.ok(t.svc.stats.scans >= count, 'every file got a header read');
    assert.ok(turns > count / 200, 'the work was given in slices: the event loop had ' + turns + ' turns for ' + count + ' files');
    // a single huge folder pages too
    for (let i = 0; i < 3500; i++) fs.writeFileSync(path.join(t.root, 'flat' + (i + 1) + '.gb'), body);
    let n = 0, pages = 0, cursor = null; const first = await t.svc.listDir(t.rootId, '', null);
    cursor = first.next; n += first.entries.length; pages++;
    while (cursor) { const r = await listed(t.svc, t.rootId, '', cursor); n += r.entries.length; cursor = r.next; pages++; }
    assert.strictEqual(n, dirs + 3501); assert.ok(pages >= 4);
  } finally { spinning = false; t.done(); }
});
