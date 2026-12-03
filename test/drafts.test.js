const test = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const crypto = require('node:crypto');
const F = require('../app/js/core/formats.js');
const D = require('../app/js/store/drafts.js');
const H = require('../app/js/core/fileheader.js');
const draftsHost = require('../electron/drafts-host.js');
const savefile = require('../electron/savefile.js');
const ids = { create: require('./helpers/idgen.js') };

const sha = b => crypto.createHash('sha256').update(b).digest('hex');
const tmp = () => fs.mkdtempSync(path.join(os.tmpdir(), 'cb-drafts-'));

test('draft names are safe, dated and end in .gb', () => {
  const d = new Date(2026, 10, 11, 9, 32);
  assert.strictEqual(D.draftName('Untitled', d, 'a1b2c3', 'darwin'), 'Untitled-20261111-0932-a1b2.gb');
  assert.strictEqual(D.draftName('con', d, 'ffff', 'win32'), '_con-20261111-0932-ffff.gb');
  assert.ok(!/[/\\:*?"<>|]/.test(D.draftName('a/b:c*d', d, '0000', 'win32')));
  assert.strictEqual(D.draftName('', d, '0000', 'darwin').slice(0, 8), 'Untitled');
});

test('an empty document is never a draft; a new file gets an identifier and a Created line that survive the GenBank writer', () => {
  assert.ok(D.isEmptyDoc(F.makeDoc({ name: 'x', seq: '' })));
  assert.ok(!D.isEmptyDoc(F.makeDoc({ name: 'x', seq: 'A' })));
  const id = ids.create().next();
  const doc = F.makeDoc({ name: 'x', seq: 'ACGTACGT' });
  const stamped = D.stampNew(doc, id, '2026-11-11T09:00:00.000Z');
  assert.strictEqual(doc.meta.source, undefined, 'the live document is not changed');
  const back = F.parse('x.gb', new TextEncoder().encode(F.writeGenBank(stamped))).docs[0];
  assert.deepStrictEqual(back.meta.history.map(h => h.label), ['Created']);
  assert.strictEqual(H.scanHead(Buffer.from(F.writeGenBank(stamped)), 'x.gb').id, id);
  const again = D.stampNew(back, id, 'later');
  assert.strictEqual(again.meta.history.length, 1, 'an existing history is kept as it is');
});

test('what to do with a recovery copy at start', () => {
  const P = D.planRecovery;
  assert.strictEqual(P({ diskHash: 'd', baseHash: 'b', draftHash: 'd' }), 'complete');
  assert.strictEqual(P({ diskHash: 'd', baseHash: 'b', draftHash: 'x', draftStyledHash: 'd' }), 'complete');
  assert.strictEqual(P({ diskHash: 'b', baseHash: 'b', draftHash: 'x' }), 'restore');
  assert.strictEqual(P({ diskHash: 'z', baseHash: 'b', draftHash: 'x' }), 'conflict');
  assert.strictEqual(P({ diskHash: null, baseHash: 'b', draftHash: 'x' }), 'restore-missing');
});

test('writes follow the changes: 2 seconds after the last, at most every 10 seconds, 60 for huge documents', () => {
  let now = 0; const timers = new Map(); let n = 1; const log = [];
  const fake = { now: () => now, setTimeout: (fn, ms) => { const id = n++; timers.set(id, { fn, at: now + ms }); return id; }, clearTimeout: id => timers.delete(id) };
  const advance = ms => { const end = now + ms; for (;;) { const due = [...timers.entries()].filter(([, t]) => t.at <= end).sort((a, b) => a[1].at - b[1].at)[0]; if (!due) break; now = due[1].at; timers.delete(due[0]); due[1].fn(); } now = end; };
  const s = D.createScheduler(fake, k => log.push([k, now]));
  s.touch('a'); advance(1000); s.touch('a'); advance(1000);
  assert.strictEqual(log.length, 0, 'still being changed');
  advance(1500);
  assert.deepStrictEqual(log, [['a', 3000]]);
  s.touch('a'); advance(2500);                          // 3 s after the last write: held back to the 10 s gap
  assert.strictEqual(log.length, 1);
  advance(8000);
  assert.deepStrictEqual(log[1], ['a', 13000]);
  s.touch('big', 30e6); advance(30000); assert.strictEqual(log.filter(l => l[0] === 'big').length, 1, 'the first write of a big document is not held');
  s.touch('big', 30e6); advance(20000); assert.strictEqual(log.filter(l => l[0] === 'big').length, 1, 'but the next waits for 60 s');
  advance(40000); assert.strictEqual(log.filter(l => l[0] === 'big').length, 2);
  s.touch('c'); assert.strictEqual(s.pending(), 1); s.flushAll(); assert.strictEqual(log[log.length - 1][0], 'c');
  s.touch('d'); s.cancel('d'); advance(60000); assert.ok(!log.some(l => l[0] === 'd'));
});

function host(extra) {
  const base = tmp(), user = path.join(base, 'user'), docs = path.join(base, 'docs');
  fs.mkdirSync(user); fs.mkdirSync(docs);
  const trashed = [];
  const stamps = new Map();
  const h = draftsHost.create(Object.assign({ userData: () => user, documents: () => docs, platform: 'darwin', trash: async p => { trashed.push(p); fs.unlinkSync(p); }, stampOf: p => stamps.get(p) || null }, extra || {}));
  return { base, user, docs, h, trashed, stamps, done: () => fs.rmSync(base, { recursive: true, force: true }) };
}
const gb = (name, seq) => F.writeGenBank(F.makeDoc({ name, seq, circular: false }));

test('a draft is a visible file in Documents/CloneBio/Drafts, rewritten in place, and only drafts can be touched', async () => {
  const t = host();
  try {
    assert.ok(!fs.existsSync(path.join(t.docs, 'CloneBio')), 'nothing is created before there is a draft');
    const a = t.h.writeDraft({ name: 'My plasmid', text: gb('My_plasmid', 'ACGT') });
    assert.strictEqual(path.dirname(a.path), path.join(t.docs, 'CloneBio', 'Drafts'));
    assert.match(path.basename(a.path), /^My plasmid-\d{8}-\d{4}-[0-9a-f]{4}\.gb$/);
    const b = t.h.writeDraft({ path: a.path, name: 'x', text: gb('My_plasmid', 'ACGTACGT') });
    assert.strictEqual(b.path, a.path);
    assert.match(fs.readFileSync(a.path, 'utf8'), /ORIGIN[\s\S]*acgtacgt/);
    assert.deepStrictEqual(fs.readdirSync(path.dirname(a.path)), [path.basename(a.path)], 'no temporary file is left');
    assert.throws(() => t.h.writeDraft({ path: path.join(t.docs, 'other.gb'), text: 'x' }), /not a draft/);
    assert.throws(() => t.h.writeDraft({ path: path.join(path.dirname(a.path), '..', 'x.gb'), text: 'x' }), /not a draft/);
    assert.strictEqual(await t.h.discardDraft(path.join(t.docs, 'other.gb')), false);
    assert.strictEqual(await t.h.discardDraft(a.path), true);
    assert.deepStrictEqual(t.trashed, [a.path]);
  } finally { t.done(); }
});

test('if Documents cannot be written, drafts go to the app-data folder', () => {
  // Documents is made to point inside an ordinary file, so making CloneBio/Drafts under it fails on every system.
  // (chmod was used here before: it does nothing to a directory on Windows and nothing at all when run as root.)
  const blocker = path.join(tmp(), 'not-a-folder');
  fs.writeFileSync(blocker, 'this is a file, so no folder can be made inside it');
  const t = host({ documents: () => blocker });
  try {
    const a = t.h.writeDraft({ name: 'x', text: gb('x', 'ACGT') });
    assert.strictEqual(path.dirname(a.path), path.join(t.user, 'Drafts'));
    assert.strictEqual(fs.readFileSync(a.path, 'utf8'), gb('x', 'ACGT'), 'the draft is written where it fell back to');
  } finally { t.done(); }
});

test('recovery copies: kept per file, restored when the file is as it was, cleaned when a save finished, conflict when another program changed it', () => {
  const t = host();
  try {
    const dir = path.join(t.base, 'lab'); fs.mkdirSync(dir);
    const orig = Buffer.from(gb('p', 'ACGT')), file = path.join(dir, 'p.gb');
    fs.writeFileSync(file, orig);
    t.stamps.set(file, { stamp: { size: orig.length, mtimeMs: 1, sha256: sha(orig) }, style: { eol: '\n', bom: false } });
    const edited = gb('p', 'ACGTACGTAA');
    t.h.writeRecovery({ path: file, text: edited });
    let scan = t.h.scan();
    assert.deepStrictEqual(scan.map(x => x.status), ['restore']);
    assert.strictEqual(scan[0].text, edited);
    assert.strictEqual(fs.readFileSync(file, 'utf8'), orig.toString(), 'the person\'s file is untouched');
    // the same edits written twice are one copy
    t.h.writeRecovery({ path: file, text: edited });
    assert.strictEqual(fs.readdirSync(path.join(t.user, 'recovery')).filter(n => n.endsWith('.json')).length, 1);
    // another program changed the file
    fs.writeFileSync(file, gb('p', 'GGGGGGGG'));
    assert.deepStrictEqual(t.h.scan().map(x => x.status), ['conflict']);
    // the save finished (killed after the rename, before the cleanup): the file now equals the edits
    fs.writeFileSync(file, edited);
    assert.deepStrictEqual(t.h.scan(), []);
    assert.deepStrictEqual(fs.readdirSync(path.join(t.user, 'recovery')), [], 'completed copies are removed');
    // the file is gone
    t.h.writeRecovery({ path: file, text: edited }); fs.unlinkSync(file);
    assert.deepStrictEqual(t.h.scan().map(x => x.status), ['restore-missing']);
    t.h.clearRecovery(file);
    assert.deepStrictEqual(t.h.scan(), []);
  } finally { t.done(); }
});

test('a recovery copy of a file with Windows line ends and a byte-order mark is recognised as a finished save', () => {
  const t = host();
  try {
    const file = path.join(t.base, 'w.gb'), orig = Buffer.from(gb('w', 'ACGT'));
    fs.writeFileSync(file, orig);
    const style = { eol: '\r\n', bom: true };
    t.stamps.set(file, { stamp: { size: orig.length, mtimeMs: 1, sha256: sha(orig) }, style });
    const edited = gb('w', 'ACGTACGT');
    t.h.writeRecovery({ path: file, text: edited });
    fs.writeFileSync(file, savefile.applyStyle(edited, style));
    assert.deepStrictEqual(t.h.scan(), []);
  } finally { t.done(); }
});

test('taking theirs shelves the edits; shelved edits older than 30 days are removed, newer ones kept', () => {
  let clock = Date.parse('2026-11-11T00:00:00Z');
  const t = host({ now: () => clock });
  try {
    const file = path.join(t.base, 'p.gb'); fs.writeFileSync(file, gb('p', 'ACGT'));
    t.h.writeRecovery({ path: file, text: gb('p', 'ACGTA') });
    assert.ok(t.h.shelve(file));
    assert.deepStrictEqual(t.h.scan(), []);
    const shelf = path.join(t.user, 'recovery', 'shelved');
    assert.strictEqual(fs.readdirSync(shelf).length, 2);
    clock += 29 * 86400000; t.h.pruneShelf();
    assert.strictEqual(fs.readdirSync(shelf).length, 2);
    // the files' own modification time is what counts: age them
    for (const n of fs.readdirSync(shelf)) fs.utimesSync(path.join(shelf, n), new Date(clock - 31 * 86400000), new Date(clock - 31 * 86400000));
    t.h.pruneShelf();
    assert.strictEqual(fs.readdirSync(shelf).length, 0);
  } finally { t.done(); }
});

test('leftover temporary files from an interrupted save are removed after ten minutes, and nothing else is', () => {
  const t = host();
  try {
    const dir = path.join(t.base, 'lab'); fs.mkdirSync(dir);
    const old = path.join(dir, '.~clonebio-ab12cd34.tmp'), fresh = path.join(dir, '.~clonebio-00ff00ff.tmp'), mine = path.join(dir, 'keep.gb'), lookalike = path.join(dir, '.~clonebio-notmine.tmp');
    for (const f of [old, fresh, mine, lookalike]) fs.writeFileSync(f, 'x');
    const past = new Date(fs.statSync(old).mtimeMs - 11 * 60000);
    fs.utimesSync(old, past, past); fs.utimesSync(lookalike, past, past);
    assert.strictEqual(t.h.cleanTemps([dir, path.join(t.base, 'missing')]), 1);
    assert.ok(!fs.existsSync(old) && fs.existsSync(fresh) && fs.existsSync(mine) && fs.existsSync(lookalike));
  } finally { t.done(); }
});

test('killed during a save: before the rename the file is the old one and the edits come back; after it the file is the new one and the copy is cleaned up', async () => {
  const { spawnSync } = require('node:child_process');
  for (const at of ['before-rename', 'after-rename']) {
    const t = host();
    try {
      const file = path.join(t.base, 'p.gb'), orig = gb('p', 'ACGT'), edited = gb('p', 'ACGTACGTAA');
      fs.writeFileSync(file, orig);
      const script = `
        const fs = require('node:fs'), fsp = require('node:fs/promises');
        const S = require(${JSON.stringify(path.join(__dirname, '..', 'electron', 'savefile.js'))});
        const H = require(${JSON.stringify(path.join(__dirname, '..', 'electron', 'drafts-host.js'))});
        const file = ${JSON.stringify(file)}, edited = ${JSON.stringify(edited)}, user = ${JSON.stringify(t.user)};
        (async () => {
          const bytes = fs.readFileSync(file);
          const stamp = await S.stampFile(file, bytes);
          const h = H.create({ userData: () => user, documents: () => user, stampOf: () => ({ stamp, style: { eol: '\\n', bom: false } }) });
          h.writeRecovery({ path: file, text: edited });
          const at = ${JSON.stringify(at)};
          if (at === 'after-rename') { const real = fsp.rename; fsp.rename = async (a, b) => { await real(a, b); process.kill(process.pid, 'SIGKILL'); }; }
          await S.saveFileSafely(file, edited, { baseline: stamp, afterCheck: at === 'before-rename' ? () => process.kill(process.pid, 'SIGKILL') : null });
        })();`;
      const r = spawnSync(process.execPath, ['-e', script], { encoding: 'utf8' });
      // Windows has no signals: TerminateProcess leaves signal null and a non-zero exit. Either way the child must not
      // have finished its work, which is what the rest of this test reads off the files it left behind.
      assert.ok(r.signal === 'SIGKILL' || (r.signal === null && r.status !== 0), at + ': the child was stopped there (signal ' + r.signal + ', status ' + r.status + ')');
      const now = fs.readFileSync(file, 'utf8');
      const h2 = draftsHost.create({ userData: () => t.user, documents: () => t.user });
      const scan = h2.scan();
      if (at === 'before-rename') {
        assert.strictEqual(now, orig, 'the old file is whole');
        assert.deepStrictEqual(scan.map(x => x.status), ['restore']);
        assert.strictEqual(scan[0].text, edited);
        assert.ok(fs.readdirSync(t.base).some(n => /^\.~clonebio-.*\.tmp$/.test(n)), 'a temporary file is left for the start-up cleanup');
      } else {
        assert.strictEqual(now, edited, 'the new file is whole');
        assert.deepStrictEqual(scan, [], 'the finished save needs no recovery');
      }
    } finally { t.done(); }
  }
});
