// Wave 1 spec 02, F16: a synthetic folder of 5,000 sequence files. Listing is paged, only the start of each file is read, the index can be
// thrown away and rebuilt, it lives in the sidecar only when one already exists (else in app data), and merely looking changes nothing.
// The tests assert what was read and written, never elapsed time (unit tests may not read a clock; speed budgets live in test/perf).
const test = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const fsp = require('node:fs/promises');
const os = require('node:os');
const path = require('node:path');
const crypto = require('node:crypto');
const rootsLib = require('../electron/roots.js');
const folders = require('../electron/folders.js');

const tmp = p => fs.mkdtempSync(path.join(os.tmpdir(), p));
const N = 5000;
const body = (i, extra) => 'LOCUS       s' + i + '                 120 bp    DNA     linear   UNK 01-JAN-1980\nDEFINITION  synthetic ' + i + '\nFEATURES             Location/Qualifiers\n     source          1..120\n' + (extra || '') + 'ORIGIN\n        1 ' + 'acgtacgtac '.repeat(12) + '\n//\n';
const treeHash = dir => {
  const h = crypto.createHash('sha256');
  const walk = d => { for (const n of fs.readdirSync(d).sort()) { const p = path.join(d, n), st = fs.lstatSync(p); h.update(path.relative(dir, p) + (st.isDirectory() ? '/' : ':' + st.size + ':' + st.mtimeMs)); if (st.isDirectory()) walk(p); } };
  walk(dir); return h.digest('hex');
};
function build() {
  const base = tmp('cb-scale-'), data = path.join(base, 'data'), root = path.join(base, 'lab');
  fs.mkdirSync(data); fs.mkdirSync(root);
  for (let i = 0; i < N; i++) fs.writeFileSync(path.join(root, 'seq' + i + '.gb'), body(i));
  // three big files whose start already says what they are: only the start may be read
  const filler = ' '.repeat(2000) + '\n';
  for (let k = 0; k < 3; k++) fs.writeFileSync(path.join(root, 'big' + k + '.gb'), body('big' + k) + filler.repeat(1500));      // about 3 MB each
  fs.writeFileSync(path.join(root, 'seq10 (conflicted copy).gb'), body(10));
  fs.writeFileSync(path.join(root, 'seq11-DESKTOP-QX7P1.gb'), body(11));
  let n = 0;
  const roots = rootsLib.create({ file: path.join(data, 'roots.json'), mintId: () => 'id' + (++n) }).load();
  const r = roots.addFolder(root);
  const mk = () => folders.create({ roots, userData: () => data, deviceId: () => 'abcd1234ffff', emit: () => {}, debounce: 40, maxWait: 300, saveEvery: 0, isNetwork: async () => false });
  return { base, data, root, rootId: r.rootId, mk, done: () => fs.rmSync(base, { recursive: true, force: true }) };
}

test('W1-02 P1 to P5: 5,000 files list in pages, read only their starts, and looking changes nothing', async () => {
  const t = build();
  const svc = t.mk();
  const reads = { opens: 0, bytes: 0, max: 0 };
  const realOpen = fsp.open;
  fsp.open = async function (...a) {
    const fh = await realOpen.apply(this, a);
    reads.opens++;
    const realRead = fh.read.bind(fh);
    fh.read = async (...r) => { const x = await realRead(...r); reads.bytes += x.bytesRead; reads.max = Math.max(reads.max, x.bytesRead); return x; };
    return fh;
  };
  try {
    const before = treeHash(t.root), names = fs.readdirSync(t.root).length;
    // listing: pages of 1,000, no cap, natural order
    let all = [], cursor = null, pages = 0;
    do { const r = await svc.listDir(t.rootId, '', cursor); assert.ok(r && r.entries, 'listDir gave no entries: ' + ((r && r.error) || JSON.stringify(r))); all.push(...r.entries); cursor = r.next; pages++; } while (cursor);
    assert.strictEqual(all.length, N + 5);
    assert.strictEqual(pages, 6);
    assert.ok(all.findIndex(e => e.name === 'seq2.gb') < all.findIndex(e => e.name === 'seq10.gb'), 'numeric order');
    // the conflict copies are marked, and nothing else is
    const flagged = all.filter(e => e.conflict).map(e => e.name).sort();
    assert.deepStrictEqual(flagged, ['seq10 (conflicted copy).gb', 'seq11-DESKTOP-QX7P1.gb']);
    assert.deepStrictEqual(all.find(e => e.name === 'seq10 (conflicted copy).gb').conflict, { kind: 'conflicted-copy', original: 'seq10.gb' });
    // details: header-only reads, in the background, for every file
    const rels = all.filter(e => e.kind === 'file').map(e => e.rel);
    const rows = [];
    for (let i = 0; i < rels.length; i += 200) rows.push(...await svc.details(t.rootId, rels.slice(i, i + 200)));
    assert.strictEqual(rows.length, N + 5);
    const s5 = rows.find(r => r.rel === 'seq5.gb');
    assert.deepStrictEqual([s5.format, s5.name, s5.len, s5.circ], ['genbank', 's5', 120, false]);
    assert.strictEqual(reads.opens, N + 5, 'each file is opened once');
    assert.ok(reads.max <= 256 * 1024, 'no read is bigger than the start of a file: ' + reads.max);
    assert.ok(reads.bytes < 8 * 1024 * 1024, 'about the bytes of the small files plus three starts, not three 3 MB files: ' + reads.bytes);
    // find runs in the index, not on the disk
    await svc.indexReady(t.rootId);
    const found = await svc.find(t.rootId, 'seq4999');
    assert.ok(found.matches.some(m => m.rel === 'seq4999.gb'));
    // the conflict list comes from the index
    const c = svc.conflicts(t.rootId).map(x => x.rel).sort();
    assert.deepStrictEqual(c, ['seq10 (conflicted copy).gb', 'seq11-DESKTOP-QX7P1.gb']);
    svc.flush();
    // nothing was written inside the folder, and no hidden folder was made
    assert.strictEqual(treeHash(t.root), before);
    assert.strictEqual(fs.readdirSync(t.root).length, names);
    assert.ok(!fs.existsSync(path.join(t.root, '.clonebio')));
  } finally { fsp.open = realOpen; svc.closeAll(); t.done(); }
});

test('W1-02 P6 to P9: the index is cache only: app data first, the sidecar when it already exists, rebuilt when it is damaged', async () => {
  const t = build();
  try {
    // 1) first run: the index goes to app data and the folder is untouched
    let svc = t.mk();
    svc.open(t.rootId); await svc.indexReady(t.rootId); svc.flush(); svc.closeAll();
    const appCache = path.join(t.data, 'cache');
    const files = fs.existsSync(appCache) ? fs.readdirSync(appCache) : [];
    assert.strictEqual(files.length, 1, 'one index file in app data');
    assert.ok(!fs.existsSync(path.join(t.root, '.clonebio')), 'no hidden folder was made inside the folder');
    // 2) second run: every file comes from the cache
    svc = t.mk();
    svc.open(t.rootId); await svc.indexReady(t.rootId);
    assert.strictEqual(svc.stats.scans, 0, 'nothing was read again');
    svc.closeAll();
    // 3) a damaged cache is rebuilt, not trusted
    fs.writeFileSync(path.join(appCache, files[0]), '{"kind":"index","schema":1,"device":"abcd1234"}\nnot json\n{"rel":"seq1.gb"}\n');
    svc = t.mk();
    svc.open(t.rootId); await svc.indexReady(t.rootId);
    assert.ok(svc.stats.scans >= N, 'a damaged index meant everything was read again: ' + svc.stats.scans);
    svc.closeAll();
    // 4) with a sidecar already there, the cache goes inside it, per device, and app data is not used for this folder again
    fs.mkdirSync(path.join(t.root, '.clonebio'));
    fs.rmSync(appCache, { recursive: true, force: true });
    svc = t.mk();
    svc.open(t.rootId); await svc.indexReady(t.rootId); svc.flush(); svc.closeAll();
    assert.ok(fs.existsSync(path.join(t.root, '.clonebio', 'cache', 'index-abcd1234.jsonl')));
    assert.ok(!fs.existsSync(appCache));
    // 5) the same cache in a list of other devices' files is never read: a different device rebuilds
    const other = folders.create({ roots: rootsLib.create({ file: path.join(t.data, 'roots.json'), mintId: () => 'x' }).load(), userData: () => t.data, deviceId: () => 'ffff0000aaaa', emit: () => {}, saveEvery: 0, isNetwork: async () => false });
    other.open(t.rootId); await other.indexReady(t.rootId);
    assert.ok(other.stats.scans >= N, 'another computer\'s index is not used');
    other.closeAll();
  } finally { t.done(); }
});
